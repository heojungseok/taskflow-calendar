use analyzer::{Evidence, LogLine, Service};

const NOISE: [&str; 3] = [
    "WARN  c.t.Cache : Cache miss rate high",
    "WARN  c.t.Warmup : Warmup finished in slow mode",
    "ERROR c.t.Noise : Optional integration unavailable",
];
const TIME_SHIFT: u64 = 3_600;

pub(crate) fn variants(evidence: &Evidence) -> Vec<(&'static str, Evidence)> {
    let with_logs = |logs: Vec<LogLine>| Evidence {
        logs,
        ..evidence.clone()
    };
    let map_logs = |change: &dyn Fn(&LogLine) -> LogLine| {
        with_logs(evidence.logs.iter().map(change).collect())
    };
    let mut reversed = evidence.logs.clone();
    reversed.reverse();
    let noisy = evidence
        .logs
        .iter()
        .cloned()
        .chain(NOISE.iter().map(|text| LogLine {
            service: Service::new("backend"),
            at_unix: evidence.logs.last().map_or(0, |l| l.at_unix),
            text: (*text).to_owned(),
        }))
        .collect();
    vec![
        (
            "숫자",
            map_logs(&|l| LogLine {
                text: shift_digits(&l.text),
                ..l.clone()
            }),
        ),
        (
            "시각",
            map_logs(&|l| LogLine {
                at_unix: l.at_unix + TIME_SHIFT,
                ..l.clone()
            }),
        ),
        ("순서", with_logs(reversed)),
        ("잡음", with_logs(noisy)),
        (
            "스택 제거",
            map_logs(&|l| LogLine {
                text: strip_stack(&l.text),
                ..l.clone()
            }),
        ),
    ]
}

fn shift_digits(text: &str) -> String {
    text.chars()
        .map(|c| match c.to_digit(10) {
            Some(d) => char::from_digit((d + 3) % 10, 10).unwrap_or(c),
            None => c,
        })
        .collect()
}

fn strip_stack(text: &str) -> String {
    text.split_once(" | ")
        .map_or(text, |(head, _)| head)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(at_unix: u64, text: &str) -> LogLine {
        LogLine {
            service: Service::new("backend"),
            at_unix,
            text: text.to_owned(),
        }
    }

    fn evidence() -> Evidence {
        Evidence {
            logs: vec![
                line(
                    100,
                    "ERROR c.t.A : id 120 traceId=a1b2 | java.io.IOException: x | at a.B",
                ),
                line(200, "WARN  c.t.B : slow"),
            ],
            ..Evidence::default()
        }
    }

    fn texts(evidence: &Evidence) -> Vec<&str> {
        evidence.logs.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn each_variant_changes_one_thing_about_the_logs_and_is_deterministic() {
        let all = variants(&evidence());

        let names: Vec<&str> = all.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["숫자", "시각", "순서", "잡음", "스택 제거"]);
        let by = |name: &str| &all.iter().find(|(n, _)| *n == name).unwrap().1;

        assert_eq!(
            texts(by("숫자")),
            [
                "ERROR c.t.A : id 453 traceId=a4b5 | java.io.IOException: x | at a.B",
                "WARN  c.t.B : slow"
            ]
        );
        assert_eq!(
            by("시각")
                .logs
                .iter()
                .map(|l| l.at_unix)
                .collect::<Vec<_>>(),
            [3_700, 3_800]
        );
        assert_eq!(
            texts(by("순서")),
            ["WARN  c.t.B : slow", texts(&evidence())[0]]
        );
        let noisy = texts(by("잡음"));
        assert_eq!(noisy.len(), 5);
        assert_eq!(&noisy[..2], &texts(&evidence())[..]);
        assert_eq!(
            texts(by("스택 제거")),
            ["ERROR c.t.A : id 120 traceId=a1b2", "WARN  c.t.B : slow"]
        );
        assert_eq!(
            all.iter().map(|(_, e)| e.clone()).collect::<Vec<_>>(),
            variants(&evidence())
                .into_iter()
                .map(|(_, e)| e)
                .collect::<Vec<_>>()
        );
    }
}
