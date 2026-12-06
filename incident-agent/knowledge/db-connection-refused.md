# DB에 연결하지 못해 요청이 실패함

- 식별 패턴: `ERROR o.a.c.c.C.[.[.[.[dispatcherServlet] : Servlet.service() for servlet [dispatcherServlet] in context with path [] threw exception [ConnectException]`
- 로거: `org.apache.catalina.core.ContainerBase.[Tomcat].[localhost].[/].[dispatcherServlet]`
- 관련 알림: backend error logs
- 방문자 유발: 불가
- 근거 출처: 재현
- 확정: 대기

## 증상
요청이 500으로 끝나고 같은 ERROR 줄이 `ConnectException`으로 반복된다. 함께 남는 WARN: Hikari `Failed to validate connection`, `Connection is not available, request timed out`(`total=0, active=0`: 풀에 연결이 아예 없음), `HHH000247`(`SQLState: 08001`), Outbox 대기 게이지 조회 실패(`DataAccessResourceFailureException`). 재현 중 `backend_up`이 잠깐 0으로 떨어졌다.

## 원인
backend가 DB에 TCP 연결을 맺지 못한다. 재현에서는 DB 컨테이너를 60초 멈췄다(재시작·OOM 상황). ERROR 줄은 `dispatcherServlet`의 일반 문구라 예외 이름 `ConnectException`으로만 구분된다. 풀 고갈(`SQLTransientConnectionException`)은 같은 `Connection is not available` WARN을 내지만 `active`가 `total`과 같아 연결은 있고 모두 쓰이는 중이라는 점이 다르다.

## 확인할 것
- DB 컨테이너가 떠 있는지, 최근에 재시작됐거나 메모리 부족으로 종료됐는지
- WARN의 `total`이 0인지(연결 없음) `active`가 `total`과 같은지(연결 고갈)

## 조치
DB부터 복구한다. backend 재시작이 도움이 되는지, DB가 돌아온 뒤 backend가 스스로 회복하는지는 재현 환경에서 아직 검증하지 않았다.
