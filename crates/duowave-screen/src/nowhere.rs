//! A Mac: the app reads the screen itself.

use crate::keys::Chord;
use crate::{Element, Program, Starter};

const NOT_HERE: &str = "the app itself does this on a Mac";

pub(crate) fn element_at(_x: i32, _y: i32, _pressed: fn(&str) -> bool) -> Option<Element> {
    None
}

pub(crate) fn focused(_pressed: fn(&str) -> bool) -> Option<Element> {
    None
}

pub(crate) fn front() -> Option<Program> {
    None
}

pub(crate) fn front_id() -> Option<String> {
    None
}

pub(crate) fn find(_name: &str) -> Option<Program> {
    None
}

pub(crate) fn open(_program: &Program, _starter: Starter) -> Result<(), String> {
    Err(NOT_HERE.into())
}

pub(crate) fn press_keys(_chord: &Chord) -> Result<(), String> {
    Err(NOT_HERE.into())
}

pub(crate) fn scroll(_notches: i32) -> Result<(), String> {
    Err(NOT_HERE.into())
}

pub(crate) fn out_of_reach(_at: Option<(i32, i32)>) -> bool {
    false
}

pub(crate) fn see_through() -> bool {
    true
}

pub(crate) fn wayland() -> bool {
    false
}

pub(crate) fn can_hide_from_capture() -> bool {
    false
}

pub(crate) fn watch(_on: bool) {}

pub(crate) fn leave() {}
