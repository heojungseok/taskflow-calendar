# 요청 처리 중 예상하지 못한 NullPointerException이 발생함

- 식별 패턴: `ERROR c.t.common.GlobalExceptionHandler : Unexpected error [NullPointerException]`
- 로거: `com.taskflow.common.GlobalExceptionHandler`
- 관련 알림: backend error logs
- 방문자 유발: 가능
- 근거 출처: 재현
- 확정: 대기

## 증상
특정 API가 500을 내고 `GlobalExceptionHandler`가 `Unexpected error`와 `NullPointerException` 스택을 남긴다. 같은 요청이 반복되면 ERROR 줄도 같이 반복된다.

## 원인
코드가 null인 값을 가정하고 호출했다. 재현에서는 마감일이 없는 작업을 마감일 순으로 정렬하는 커밋을 배포하자 `Comparator`가 NPE를 던졌고 목록 API가 500을 냈다. 이 식별 패턴은 모든 NPE에 걸리므로 실제 원인은 스택의 첫 `com.taskflow` 줄로 확인해야 한다.

## 확인할 것
- 오류가 직전 배포 이후에 처음 나타났는지(배포 시각과 ERROR 첫 시각 비교)
- 스택의 첫 `com.taskflow` 줄과 그 파일이 직전 커밋의 변경 파일에 있는지
- 같은 API만 실패하는지

## 조치
직전 배포 이후에 시작됐고 변경 파일이 스택과 겹치면 배포 탓으로 보고 되돌리기를 검토한다. 배포와 무관하면 스택의 첫 `com.taskflow` 줄에서 null이 된 값을 고친다. 재현 환경에서 되돌린 뒤 복구 여부는 아직 검증하지 않았다.
