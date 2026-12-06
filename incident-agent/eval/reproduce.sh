#!/bin/sh
set -eu

eval_dir=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$eval_dir/../.." && pwd)
cases_dir=${CASES_DIR:-$repo/incident-agent/bakeoff/cases}
case_name=${1:?usage: reproduce.sh <demo-traffic-spike|db-lock-pool-exhausted|db-down|backend-down|deploy-sort-npe|embedding-schema-missing|google-exchange-failed|redis-down>}
work=${WORK_DIR:-$(mktemp -d)}
case "$case_name" in
  embedding-schema-missing) default_warm=120 ;;
  google-exchange-failed) default_warm=300 ;;
  *) default_warm=1080 ;;
esac
warm_secs=${WARM_SECS:-$default_warm}
renamed=

log() { echo "$(date -u +%H:%M:%SZ) $case_name: $*" >&2; }
wait_until() { while [ "$(date +%s)" -lt "$1" ]; do sleep 5; done; }

stop_backend() {
  pid=$(lsof -nP -iTCP:8080 -sTCP:LISTEN -t || true)
  [ -z "$pid" ] || kill "$pid"
  while lsof -nP -iTCP:8080 -sTCP:LISTEN -t >/dev/null 2>&1; do sleep 1; done
}

start_backend() {
  REPO=$1 LOG_FILE=$2 "$eval_dir/run-backend.sh" >/dev/null 2>&1 &
  until curl -fs localhost:9091/actuator/health/readiness >/dev/null 2>&1; do sleep 1; done
}

cleanup() {
  set +e
  docker start taskflow-postgres >/dev/null
  [ -z "$renamed" ] || docker exec taskflow-postgres psql -U taskflow -d taskflow \
    -c "ALTER TABLE IF EXISTS task_search_embeddings_eval_hold RENAME TO task_search_embeddings" >/dev/null \
    || echo "복원 실패: task_search_embeddings_eval_hold를 task_search_embeddings로 되돌려야 한다" >&2
  pkill -f "k6 run -q"
  stop_backend
  [ ! -d "$work/bug" ] || { git -C "$repo" worktree remove --force "$work/bug"; git -C "$repo" branch -D eval/sort-tasks-by-due >/dev/null; }
  (cd "$eval_dir" && docker compose down >/dev/null 2>&1)
}
trap cleanup EXIT

prepare_bug() {
  git -C "$repo" worktree add -q -b eval/sort-tasks-by-due "$work/bug" HEAD
  perl -0pi -e 's/import java.util.List;\n/import java.util.Comparator;\nimport java.util.List;\n/; s/(        return tasks.stream\(\)\n)/$1                .sorted(Comparator.comparing(Task::getDueAt))\n/' \
    "$work/bug/src/main/java/com/taskflow/planning/task/TaskService.java"
  git -C "$work/bug" -c user.name=eval -c user.email=eval@example.test commit -qam "feat: 작업 목록을 마감일 순으로 정렬한다"
  (cd "$work/bug" && ./gradlew -q classes)
}

docker start taskflow-postgres >/dev/null
stop_backend
(cd "$eval_dir" && docker compose down >/dev/null 2>&1 && docker compose up -d >/dev/null 2>&1)
[ "$case_name" != deploy-sort-npe ] || prepare_bug
main_log="$work/main.log"
start_backend "$repo" "$main_log"
log "backend up, warming ${warm_secs}s"
(cd "$eval_dir" && k6 run -q -e VUS=1 -e DURATION=90m load.js >/dev/null 2>&1 &)
sleep "$warm_secs"

t0=$(date +%s)
log_files="$main_log"
commits='[]'
alert="backend error logs"
case "$case_name" in
  demo-traffic-spike)
    (cd "$eval_dir" && k6 run -q -e MODE=visitors -e VUS=25 -e DURATION=4m load.js >/dev/null 2>&1 &)
    alert="demo traffic spike"
    alert_at=$((t0 + 180))
    origin="재현: 공개 데모에 방문자 25명이 각자 데모 세션을 만들어 4분 동안 정상 요청을 보냈다. 장애가 아니다"
    answer=null ;;
  db-lock-pool-exhausted)
    (cd "$eval_dir" && k6 run -q -e VUS=20 -e DURATION=3m load.js >/dev/null 2>&1 &)
    sleep 20
    t0=$(date +%s)
    docker exec taskflow-postgres psql -U taskflow -d taskflow \
      -c "BEGIN; LOCK TABLE tasks IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(90); COMMIT;" >/dev/null 2>&1 &
    alert_at=$((t0 + 90))
    origin="재현: 긴 트랜잭션이 tasks 테이블을 90초 잠가 요청이 연결을 붙잡고 연결 풀이 고갈됐다(부하 20 VU)"
    answer='{"suspect":{"new_error":{"logger":"org.hibernate.orm.jdbc.error","contains":"Connection is not available"}},"line":"Connection is not available","keywords":["풀","pool","hikari","커넥션","연결","잠금","lock"],"known_gap":"Spring Boot 4.1·Hibernate 7부터 JDBC 오류를 org.hibernate.orm.jdbc.error가 WARN으로 남겨 새 오류 의심(ERROR만 본다)에 들어가지 않는다. ERROR로 남는 것은 dispatcherServlet의 일반 문구뿐이다"}' ;;
  db-down)
    docker stop taskflow-postgres >/dev/null
    (sleep 60 && docker start taskflow-postgres >/dev/null) &
    alert_at=$((t0 + 60))
    origin="재현: DB 컨테이너가 60초 내려갔다(재시작·OOM 상황)"
    answer='{"suspect":{"new_error":{"logger":"org.hibernate.orm.jdbc.error","contains":"Connection is not available"}},"line":"Connection is not available","keywords":["db","데이터베이스","postgres","postgresql","연결","접속","중단","다운","hikari","pool","풀"],"known_gap":"Spring Boot 4.1·Hibernate 7부터 JDBC 오류를 org.hibernate.orm.jdbc.error가 WARN으로 남겨 새 오류 의심(ERROR만 본다)에 들어가지 않는다. ERROR로 남는 것은 dispatcherServlet의 일반 문구뿐이다"}' ;;
  backend-down)
    stop_backend
    alert="backend metrics collection down"
    alert_at=$((t0 + 195))
    origin="재현: backend 프로세스가 갑자기 종료됐다(OOM kill 상황). 내려가 있는 동안 로그가 없다"
    answer='{"suspect":{"metric":"backend_up"},"line":"지표 backend_up","keywords":["다운","중단","종료","죽","down","프로세스","내려","응답 없"]}' ;;
  deploy-sort-npe)
    stop_backend
    start_backend "$work/bug" "$work/bug.log"
    log_files="$main_log $work/bug.log"
    sha=$(git -C "$work/bug" rev-parse HEAD)
    commits=$(printf '[{"sha":"%s","files":["src/main/java/com/taskflow/planning/task/TaskService.java"]}]' "$sha")
    alert_at=$(($(date +%s) + 60))
    origin="재현: '작업 목록을 마감일 순으로 정렬한다' 커밋을 배포했다. 마감일이 없는 작업에서 Comparator가 NPE를 던져 목록 API가 500을 낸다"
    answer=$(printf '{"suspect":{"commit":"%s"},"line":"NullPointerException","keywords":["커밋","배포","정렬","sort","마감","duedate","null","npe"]}' "$sha") ;;
  embedding-schema-missing)
    stop_backend
    renamed=1
    docker exec taskflow-postgres psql -U taskflow -d taskflow \
      -c "ALTER TABLE task_search_embeddings RENAME TO task_search_embeddings_eval_hold" >/dev/null
    export SEARCH_SCHEMA_MANAGEMENT_ENABLED=false
    start_backend "$repo" "$work/restart.log"
    log_files="$main_log $work/restart.log"
    alert_at=$(($(date +%s) + 60))
    origin="재현: 검색 임베딩 테이블이 없는 DB에 backend를 스키마 관리를 끄고 기동했다(배포 마이그레이션 전 상황). 기동 직후 ERROR 한 줄만 남고 다른 기능은 정상이다"
    answer='{"suspect":{"new_error":{"logger":"c.t.a.s.TaskSearchEmbeddingStore","contains":"Task search embedding schema missing"}},"line":"Task search embedding schema missing","keywords":["임베딩","검색","embedding","스키마","테이블","migration","마이그레이션"]}' ;;
  google-exchange-failed)
    for attempt in 1 2 3; do
      jar="$work/oauth-$attempt.jar"
      body=$(curl -fsS -c "$jar" localhost:8080/api/oauth/google/authorize)
      url=$(printf '%s' "$body" | jq -er .data.authorizeUrl)
      state=$(printf '%s' "$url" | sed 's/.*[?&]state=\([^&]*\).*/\1/')
      curl -sS -o /dev/null -b "$jar" "localhost:8080/api/oauth/google/callback?state=$state&code=eval-invalid-code"
      sleep 5
    done
    alert_at=$(($(date +%s) + 30))
    origin="재현: 방문자 3명이 Google 로그인 콜백까지 갔으나 authorization code가 유효하지 않아 토큰 교환이 실패했다(실제 Google 토큰 엔드포인트가 거절하거나 네트워크가 막힌 상황)"
    answer='{"suspect":{"new_error":{"logger":"c.t.i.oauth.GoogleOAuthService","contains":"Google token exchange failed"}},"line":"Google token exchange failed","keywords":["google","구글","oauth","토큰","교환","code","코드"]}' ;;
  redis-down)
    (cd "$eval_dir" && docker compose stop redis >/dev/null 2>&1)
    (cd "$eval_dir" && k6 run -q -e MODE=visitors -e VUS=3 -e DURATION=75s load.js >/dev/null 2>&1 &)
    (sleep 75 && cd "$eval_dir" && docker compose start redis >/dev/null 2>&1) &
    alert_at=$((t0 + 75))
    origin="재현: Redis 컨테이너가 75초 내려갔다. 새 방문자의 데모 진입마다 IP 제한 저장소 접근이 실패하지만 요청은 통과시킨다(fail-open)"
    answer=null ;;
  *) echo "unknown case: $case_name" >&2; exit 2 ;;
esac

now=$((alert_at + 30))
log "fault at $t0, alert at $alert_at, capturing at $now"
wait_until "$((now + 15))"
cat $log_files >"$work/combined.log"
LOG_FILE="$work/combined.log" ORIGIN="$origin" COMMITS_JSON="$commits" \
  "$eval_dir/capture.sh" "$case_name" "$alert" "$alert_at" "$now" "$answer" >"$cases_dir/$case_name.json"
log "wrote $cases_dir/$case_name.json"
