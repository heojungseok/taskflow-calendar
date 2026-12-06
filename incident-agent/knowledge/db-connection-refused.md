# DB에 연결하지 못해 요청이 실패함

- 식별 패턴: `ERROR o.a.c.c.C.[.[.[.[dispatcherServlet] : Servlet.service() for servlet [dispatcherServlet] in context with path [] threw exception [ConnectException]`
- 로거: `org.apache.catalina.core.ContainerBase.[Tomcat].[localhost].[/].[dispatcherServlet]`
- 관련 알림: backend error logs
- 방문자 유발: 불가
- 근거 출처: 재현
- 확정: 대기

## 증상
요청이 500으로 끝나고 같은 ERROR 줄이 `ConnectException`으로 반복된다. ERROR 줄 앞뒤로 Hikari `Failed to validate connection` WARN과 Outbox 대기 게이지 조회 실패 WARN(`DataAccessResourceFailureException`)이 함께 남는다.

## 원인
backend가 DB에 TCP 연결을 맺지 못한다. 재현에서는 DB 컨테이너를 60초 멈췄다(재시작·OOM 상황). ERROR 줄은 `dispatcherServlet`의 일반 문구라 예외 이름 `ConnectException`으로만 구분된다. 연결은 되는데 풀이 비는 경우(`SQLTransientConnectionException`)와 다른 장애다.

## 확인할 것
- DB 컨테이너가 떠 있는지, 최근에 재시작됐거나 메모리 부족으로 종료됐는지
- backend의 `backend_up`은 살아 있는데 DB 지표(`pg_connection_ratio`)가 끊겼는지

## 조치
DB부터 복구한다. DB가 돌아오기 전에는 backend를 재시작해도 같은 오류가 이어진다. DB가 돌아온 뒤 backend가 스스로 회복하는지는 재현 환경에서 아직 검증하지 않았다.
