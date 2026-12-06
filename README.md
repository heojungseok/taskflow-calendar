# TaskFlow Calendar

> 할 일을 적으면 Google Calendar 일정으로 이어지는 작업 관리 서비스

**[taskflow.heojungseok.com](https://taskflow.heojungseok.com)** · [Privacy Policy](https://taskflow.heojungseok.com/privacy) · [Terms](https://taskflow.heojungseok.com/terms)

Google 계정으로 로그인하면 Task가 Google Calendar 일정으로 생성·수정·삭제까지 따라갑니다. 계정 없이 둘러보려면 데모 로그인을 쓸 수 있습니다. 데모 데이터는 방문자별로 격리되고 24시간 뒤 삭제되며, 실제 Google Calendar는 호출하지 않습니다. AI 기능은 사용 한도 안에서만 실행하고, 한도를 넘으면 규칙 기반 응답으로 대체합니다.

<img src="docs/images/task-list.png" width="900"
alt="TaskFlow Task 목록과 같은 시각 Google Calendar에 반영된 일정"/>

## 주요 기능

- 프로젝트 단위로 Task를 만들고 상태와 변경 이력을 관리합니다
- Google 계정을 연결하면 Task 변경이 Google Calendar 일정으로 이어지고, 동기화 상태를 Task별로 확인합니다
- 한 주의 업무 요약, 다음 할 일 추천, "이번 주 안 끝난 거" 같은 자연어 검색을 같은 서버의 로컬 LLM으로 제공합니다
- 운영 상태를 Grafana 대시보드와 Discord 알림으로 확인합니다

## 구조

```mermaid
flowchart LR
    user([사용자 브라우저])
    subgraph server["운영 서버 · Docker Compose"]
        nginx["nginx<br/>React 정적 파일 · /api 프록시"]
        backend["Spring Boot backend<br/>API · Outbox Worker"]
        pg[("PostgreSQL 17<br/>+ pgvector")]
        redis[("Redis<br/>요약·추천 캐시")]
        obs["Prometheus · Loki · Grafana"]
    end
    ollama[["Ollama · 같은 호스트<br/>Gemma 4 E2B · embeddinggemma"]]
    google[("Google OAuth<br/>Google Calendar API")]
    discord([Discord 알림])

    user -->|"HTTPS · Cloudflare Tunnel"| nginx --> backend
    backend --> pg
    backend --> redis
    backend -->|"요약 · 추천 · 검색 · 임베딩"| ollama
    backend -->|"로그인 · 일정 동기화"| google
    backend -.->|"지표 · 로그"| obs
    obs -->|"알림"| discord
```

### Google Calendar 동기화

<img src="docs/images/outbox-architecture-v4.svg" width="900"
alt="Transactional Outbox 구조 — Task 저장과 Google Calendar 호출 분리"/>

Google이 느리거나 실패해도 Task는 저장되도록 **Transactional Outbox 패턴**을 씁니다. Task 저장과 같은 트랜잭션에 Outbox 레코드를 남기고, 별도 Worker가 이를 읽어 Google Calendar를 호출합니다. 실패하면 대기 시간을 늘려 재시도하고, 같은 Task의 처리 전 중간 변경은 하나로 합칩니다. [Outbox 적재](src/main/java/com/taskflow/calendarsync/outbox/CalendarOutboxService.java) · [Worker](src/main/java/com/taskflow/calendarsync/worker/CalendarOutboxWorker.java) · [Calendar 처리](src/main/java/com/taskflow/calendarsync/integration/googlecalendar/GoogleCalendarService.java)

### LLM 기능

외부 AI API 없이 같은 서버의 Ollama에서 생성(Gemma 4 E2B)과 검색 임베딩(embeddinggemma)을 돌립니다. LLM이나 Google 응답을 기다리는 동안 DB 커넥션을 쥐지 않도록 외부 호출은 트랜잭션 밖에서 합니다. 모델 호출이 실패하면 요약은 마지막 성공 결과로, 검색은 어휘 점수만으로 응답합니다. [주간 요약](docs/weekly-summary.md) · [자연어 검색](docs/search.md)

### 코드 구조

| 컨텍스트 | 담당 |
|---|---|
| `identity` | 사용자, Google OAuth, JWT 세션 |
| `planning` | 프로젝트, Task, 변경 이력 |
| `calendarsync` | Outbox, Google Calendar 연동, Worker |
| `assistant` | 주간 요약, 할 일 추천, 자연어 검색 |
| `demo` | 공개 데모 계정 만료 정리 |

의존 방향은 `assistant` → `calendarsync` → `planning` → `identity` 한쪽이고, [ArchitectureTest](src/test/java/com/taskflow/ArchitectureTest.java)가 CI에서 검사합니다.

## 기술 스택

| 구분 | 사용 기술 |
|---|---|
| Backend | Java 21, Spring Boot 4.1.3, Spring Data JPA, Spring Security, Gradle 8.14 |
| AI | Spring AI 2.1, Ollama (Gemma 4 E2B, embeddinggemma) |
| Database | PostgreSQL 17.11 + pgvector 0.8.6, Redis (선택) |
| Frontend | React 19, TypeScript 5.9, Vite 7 |
| Ops | Docker Compose, Nginx, Flyway, Cloudflare Tunnel, Prometheus, Loki, Grafana, GitHub Actions |

## 더 읽기

- 개발 당시 기록(2026년 2~4월, 이후 인증·LLM 구성이 바뀜)
  - [도메인 모델부터 Outbox까지](https://velog.io/@jungseokheo/taskflow-3week-development-retrospective)
  - [Google OAuth 연동과 운영 가시성](https://velog.io/@jungseokheo/taskflow-google-oauth-calendar-api)
  - [LLM API 연동](https://velog.io/@jungseokheo/taskflow-llm-retrospective)

## 연락처

- Email: tjrwjdgj@gmail.com
