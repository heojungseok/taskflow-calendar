use crate::tests::{A, B, RELEASE, journal, with_before};

#[test]
fn 관찰_중인_backend_배포는_대상과_시각을_돌려준다() {
    let rows = with_before(&[(A, "success", "backend")], &RELEASE[..2]);
    let observing = journal(&rows).observing().unwrap();
    assert_eq!(observing.sha.as_str(), B);
    assert_eq!(observing.target.as_str(), A);
}

#[test]
fn 관찰이_끝났거나_대상이_없으면_관찰_중이_아니다() {
    let done = with_before(&[(A, "success", "backend")], &RELEASE);
    assert!(journal(&done).observing().is_none());
    assert!(journal(&RELEASE[..2]).observing().is_none());
}
