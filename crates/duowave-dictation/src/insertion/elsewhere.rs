//! Systems other than a Mac, Windows and Linux: nothing can be seen or pressed, and there is no clipboard here. Every
//! insertion ends as [`Outcome::Failed`]: the text stays in the program.

use crate::field::{Field, Outcome};

#[derive(Debug, Default)]
pub(super) struct Focus;

pub(super) fn focus() -> (Field, Focus) {
    (Field::Unreadable, Focus)
}

pub(super) fn same(_before: &Focus, _now: &Focus) -> Option<bool> {
    None
}

pub(super) fn secure_input() -> bool {
    false
}

pub(super) fn trusted() -> bool {
    false
}

pub(super) fn keys_refused() -> Option<Outcome> {
    None
}

pub(super) fn window_refuses(_focus: &Focus) -> Option<Outcome> {
    None
}

pub(super) fn paste(_text: &str, _focus: &Focus, _keep: bool) -> Outcome {
    Outcome::Failed
}

pub(super) fn type_text(_text: &str) -> Result<(), String> {
    Err("no typing on this system".to_owned())
}

pub(super) fn copy(_text: &str) -> Result<(), String> {
    Err("no clipboard on this system".to_owned())
}
