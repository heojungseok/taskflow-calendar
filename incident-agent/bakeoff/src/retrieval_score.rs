#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Verdict {
    Hit,
    WrongDoc,
    Missed,
    Rejected,
    Spurious,
}

pub(crate) fn judge(expected: Option<&str>, answered: Option<&str>) -> Verdict {
    match (expected, answered) {
        (Some(want), Some(got)) if want == got => Verdict::Hit,
        (Some(_), Some(_)) => Verdict::WrongDoc,
        (Some(_), None) => Verdict::Missed,
        (None, None) => Verdict::Rejected,
        (None, Some(_)) => Verdict::Spurious,
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Tally {
    pub(crate) hit: usize,
    pub(crate) wrong_doc: usize,
    pub(crate) missed: usize,
    pub(crate) rejected: usize,
    pub(crate) spurious: usize,
}

impl Tally {
    pub(crate) fn of(verdicts: &[Verdict]) -> Self {
        let mut tally = Self::default();
        for verdict in verdicts {
            let slot = match verdict {
                Verdict::Hit => &mut tally.hit,
                Verdict::WrongDoc => &mut tally.wrong_doc,
                Verdict::Missed => &mut tally.missed,
                Verdict::Rejected => &mut tally.rejected,
                Verdict::Spurious => &mut tally.spurious,
            };
            *slot += 1;
        }
        tally
    }

    pub(crate) fn positives(&self) -> usize {
        self.hit + self.wrong_doc + self.missed
    }

    pub(crate) fn negatives(&self) -> usize {
        self.rejected + self.spurious
    }

    pub(crate) fn wrong_rate(&self) -> f64 {
        let total = self.positives() + self.negatives();
        if total == 0 {
            return 0.0;
        }
        (self.wrong_doc + self.spurious) as f64 / total as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_is_judged_against_the_expected_document_or_the_expected_silence() {
        assert_eq!(judge(Some("a.md"), Some("a.md")), Verdict::Hit);
        assert_eq!(judge(Some("a.md"), Some("b.md")), Verdict::WrongDoc);
        assert_eq!(judge(Some("a.md"), None), Verdict::Missed);
        assert_eq!(judge(None, None), Verdict::Rejected);
        assert_eq!(judge(None, Some("b.md")), Verdict::Spurious);
    }

    #[test]
    fn tally_separates_cases_with_a_document_from_cases_without_and_counts_wrong_answers() {
        use Verdict::*;

        let tally = Tally::of(&[Hit, Hit, Missed, WrongDoc, Rejected, Spurious, Rejected]);

        assert_eq!(
            tally,
            Tally {
                hit: 2,
                wrong_doc: 1,
                missed: 1,
                rejected: 2,
                spurious: 1
            }
        );
        assert_eq!(tally.positives(), 4);
        assert_eq!(tally.negatives(), 3);
        assert!((tally.wrong_rate() - 2.0 / 7.0).abs() < 1e-9);
        assert_eq!(Tally::default().wrong_rate(), 0.0);
    }
}
