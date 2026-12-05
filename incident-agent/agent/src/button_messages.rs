use std::collections::HashMap;

use incident::{ButtonState, Notice};

use crate::discord_render::{Message, outcome_text};

type Key = (u64, u64);

#[derive(Default)]
pub(crate) struct ButtonMessages {
    sent: HashMap<Key, (u64, Message)>,
}

fn closed(original: &Message, line: &str) -> Message {
    Message {
        text: format!("{}\n{line}", original.text),
        buttons: Vec::new(),
    }
}

impl ButtonMessages {
    pub(crate) fn remember(&mut self, notice: &Notice, message_id: u64, rendered: Message) {
        let key = match notice {
            Notice::Proposal {
                incident,
                issued_at_unix,
                ..
            }
            | Notice::Choice {
                incident,
                issued_at_unix,
                ..
            } => (*incident, *issued_at_unix),
            _ => return,
        };
        self.sent.insert(key, (message_id, rendered));
    }

    pub(crate) fn edit(&mut self, notice: &Notice) -> Option<(u64, Message)> {
        let Notice::ProposalState {
            incident,
            issued_at_unix,
            state,
        } = notice
        else {
            return None;
        };
        let key = (*incident, *issued_at_unix);
        let (message_id, original) = self.sent.get(&key)?;
        let message_id = *message_id;
        let (edited, finished) = match state {
            ButtonState::Processing => (closed(original, "처리 중"), false),
            ButtonState::Reopened => (original.clone(), false),
            ButtonState::Done { outcome } => (closed(original, &outcome_text(outcome)), true),
            ButtonState::Expired => (closed(original, "만료됐다"), true),
            ButtonState::Superseded { by } => (
                closed(original, &format!("사건 #{by}의 조치가 실행돼 닫혔다")),
                true,
            ),
        };
        if finished {
            self.sent.remove(&key);
        }
        Some((message_id, edited))
    }
}

#[cfg(test)]
mod tests {
    use contract::{GitSha, Outcome};
    use incident::{ButtonState, Notice};

    use super::*;
    use crate::discord_render::render;

    const MESSAGE_ID: u64 = 1_445_000_000_000_000_001;

    fn choice() -> Notice {
        Notice::Choice {
            incident: 7,
            target_sha: GitSha::try_from("1f2a9320000000000000000000000000000000ab".to_owned())
                .unwrap(),
            issued_at_unix: 100,
        }
    }

    fn state(state: ButtonState) -> Notice {
        Notice::ProposalState {
            incident: 7,
            issued_at_unix: 100,
            state,
        }
    }

    fn remembered() -> ButtonMessages {
        let mut messages = ButtonMessages::default();
        messages.remember(&choice(), MESSAGE_ID, render(&choice(), None));
        messages
    }

    #[test]
    fn h1_처리_중이면_같은_메시지에서_버튼을_빼고_처리_중을_붙인다() {
        let (id, edited) = remembered().edit(&state(ButtonState::Processing)).unwrap();

        assert_eq!(id, MESSAGE_ID);
        assert!(edited.buttons.is_empty());
        assert!(edited.text.contains("처리 중"), "{}", edited.text);
    }

    #[test]
    fn h2_결과가_오면_버튼_없이_결과를_붙인다() {
        let done = ButtonState::Done {
            outcome: Outcome::Failed {
                reason: "compose up failed".to_owned(),
            },
        };

        let (_, edited) = remembered().edit(&state(done)).unwrap();

        assert!(edited.buttons.is_empty());
        assert!(edited.text.contains("실패"), "{}", edited.text);
    }

    #[test]
    fn h3_다시_살리면_처음_버튼으로_돌아간다() {
        let (_, edited) = remembered().edit(&state(ButtonState::Reopened)).unwrap();

        assert_eq!(edited, render(&choice(), None));
    }

    #[test]
    fn h4_만료되면_버튼을_빼고_만료를_붙인다() {
        let (_, edited) = remembered().edit(&state(ButtonState::Expired)).unwrap();

        assert!(edited.buttons.is_empty());
        assert!(edited.text.contains("만료"), "{}", edited.text);
    }

    #[test]
    fn g10_다른_사건에서_조치가_실행되면_버튼을_빼고_그_사건을_붙인다() {
        let (_, edited) = remembered()
            .edit(&state(ButtonState::Superseded { by: 12 }))
            .unwrap();

        assert!(edited.buttons.is_empty());
        assert!(edited.text.contains("사건 #12"), "{}", edited.text);
    }

    #[test]
    fn h6_메시지를_모르면_고치지_않는다() {
        assert!(
            ButtonMessages::default()
                .edit(&state(ButtonState::Processing))
                .is_none()
        );
    }
}
