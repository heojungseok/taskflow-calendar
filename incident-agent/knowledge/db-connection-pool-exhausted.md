# DB 연결 풀이 고갈돼 요청이 대기하다 실패함

- 식별 패턴: `ERROR o.a.c.c.C.[.[.[.[dispatcherServlet] : Servlet.service() for servlet [dispatcherServlet] in context with path [] threw exception [SQLTransientConnectionException]`
- 로거: `org.apache.catalina.core.ContainerBase.[Tomcat].[localhost].[/].[dispatcherServlet]`
- 관련 알림: backend error logs
- 방문자 유발: 가능
- 근거 출처: 재현
- 확정: 대기

## 증상
요청이 연결을 기다리다 30초쯤 뒤 500으로 끝나고 같은 ERROR 줄이 `SQLTransientConnectionException`으로 반복된다. 줄 안에 `Connection is not available, request timed out`과 풀 상태(`active`가 `total`과 같고 `waiting`이 늘어남)가 남는다. `org.hibernate.orm.jdbc.error`의 `HHH000247` WARN이 함께 나온다.

## 원인
요청이 DB 연결을 붙잡은 채 풀려나지 못해 풀이 찬다. 재현에서는 긴 트랜잭션이 `tasks` 테이블을 90초 잠그고 부하 20 VU가 몰렸다. DB 자체는 살아 있어 `ConnectException`이 아니라 풀 대기 시간 초과로 실패한다. 부하가 많을 때(방문자 트래픽)도 같은 흔적이 나올 수 있다.

## 확인할 것
- `hikari_pending`과 `http_p95_seconds`가 같이 오르는지
- DB에서 오래 걸리는 트랜잭션이나 잠금이 있는지
- 방문자 트래픽이 평소보다 몰렸는지

## 조치
잠금을 쥔 트랜잭션을 찾아 끝내는 것이 먼저다. 풀이 찬 원인이 잠금이면 backend를 재시작해도 새 요청이 같은 잠금에 걸린다. 재현 환경에서 조치 후 복구 여부는 아직 검증하지 않았다.
