use analyzer::{Evidence, LogLine, Service};

const NOISE: [&str; 3] = [
    "WARN  c.t.Cache : Cache miss rate high",
    "WARN  c.t.Warmup : Warmup finished in slow mode",
    "ERROR c.t.Noise : Optional integration unavailable",
];

pub(crate) fn variants(evidence: &Evidence) -> Vec<(&'static str, Evidence)> {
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
    let stripped = evidence
        .logs
        .iter()
        .map(|l| LogLine {
            text: strip_stack(&l.text),
            ..l.clone()
        })
        .collect();
    let with_logs = |logs: Vec<LogLine>| Evidence {
        logs,
        ..evidence.clone()
    };
    vec![
        ("잡음", with_logs(noisy)),
        ("스택 제거", with_logs(stripped)),
    ]
}

fn strip_stack(text: &str) -> String {
    text.split_once(" | ")
        .map_or(text, |(head, _)| head)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use analyzer::retrieval_query;

    use super::*;

    fn line(text: &str) -> LogLine {
        LogLine {
            service: Service::new("backend"),
            at_unix: 100,
            text: text.to_owned(),
        }
    }

    fn evidence() -> Evidence {
        Evidence {
            logs: vec![
                line("ERROR c.t.A : failed traceId=a1b2 | java.io.IOException: x | at a.B"),
                line("WARN  c.t.B : slow"),
            ],
            ..Evidence::default()
        }
    }

    fn texts(evidence: &Evidence) -> Vec<&str> {
        evidence.logs.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn variants_add_noise_or_strip_stacks_and_each_changes_what_the_search_sees() {
        let all = variants(&evidence());

        let names: Vec<&str> = all.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["잡음", "스택 제거"]);
        let by = |name: &str| &all.iter().find(|(n, _)| *n == name).unwrap().1;
        let noisy = texts(by("잡음"));
        assert_eq!(noisy.len(), 5);
        assert_eq!(&noisy[..2], &texts(&evidence())[..]);
        assert_eq!(
            texts(by("스택 제거")),
            ["ERROR c.t.A : failed traceId=a1b2", "WARN  c.t.B : slow"]
        );
        let base = retrieval_query(&[], &evidence());
        for (name, variant) in &all {
            assert_ne!(retrieval_query(&[], variant), base, "{name}");
        }
        assert_eq!(
            all.iter().map(|(_, e)| e.clone()).collect::<Vec<_>>(),
            variants(&evidence())
                .into_iter()
                .map(|(_, e)| e)
                .collect::<Vec<_>>()
        );
    }
}
