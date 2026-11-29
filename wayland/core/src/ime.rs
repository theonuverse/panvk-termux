//! Input method text for clients that have no text input: typed as key events (step 2 of the IME work fills this in).

use crate::state::State;

impl State {
    pub(crate) fn ime_commit_as_keys(&mut self, _text: &str) {}
    pub(crate) fn ime_preedit_as_keys(&mut self, _text: &str) {}
    pub(crate) fn ime_delete_as_keys(&mut self, _before: u32) {}
    pub(crate) fn ime_finish_as_keys(&mut self) {}
}
