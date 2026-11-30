mod common;

use common::{
    FixedClock, Fixture, NOW, PREVIOUS_SHA, RecordingRunner, restart, rollback, valid_code,
};
use contract::{Outcome, RevertPr, RevertPrUrl};
use executor::execute;

fn created_revert_pr() -> RevertPr {
    RevertPr::Created {
        url: RevertPrUrl::try_from(
            "https://github.com/heojungseok/taskflow-calendar/pull/118".to_owned(),
        )
        .unwrap(),
    }
}

#[test]
fn rollback_result_carries_what_the_revert_pr_step_reported() {
    for reported in [created_revert_pr(), RevertPr::NotCreated {}] {
        let fixture = Fixture::new();
        let request = fixture.write_request("req-9", rollback(PREVIOUS_SHA), &valid_code());
        let runner = RecordingRunner {
            revert_pr: Some(reported.clone()),
            ..RecordingRunner::default()
        };

        let result = execute(&request, &fixture.setup, &runner, &FixedClock(NOW)).unwrap();

        assert_eq!(result.revert_pr(), Some(&reported));
        assert_eq!(fixture.result_file("req-9"), Some(result));
    }
}

#[test]
fn rollback_without_a_report_leaves_the_result_unchanged() {
    let fixture = Fixture::new();
    let request = fixture.write_request("req-10", rollback(PREVIOUS_SHA), &valid_code());

    let result = execute(
        &request,
        &fixture.setup,
        &RecordingRunner::default(),
        &FixedClock(NOW),
    )
    .unwrap();

    assert_eq!(result.revert_pr(), None);
}

#[test]
fn restart_never_carries_a_revert_pr() {
    let fixture = Fixture::new();
    let request = fixture.write_request("req-11", restart(), &valid_code());
    let runner = RecordingRunner {
        revert_pr: Some(created_revert_pr()),
        ..RecordingRunner::default()
    };

    let result = execute(&request, &fixture.setup, &runner, &FixedClock(NOW)).unwrap();

    assert_eq!(result.outcome(), &Outcome::Executed {});
    assert_eq!(result.revert_pr(), None);
}
