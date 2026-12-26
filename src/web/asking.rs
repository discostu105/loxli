//! What the pages share that change something on the Miniserver at once: may
//! it be asked now, what to say yes to first, and errors as sentences.

use anyhow::anyhow;
use serde::Serialize;

use super::{App, Failure, refused};

/// The Miniserver can be asked.
pub(super) fn ready(app: &App) -> Result<(), Failure> {
    if app.saving.lock().unwrap().running || !app.hub.reachable() {
        return Err(refused(anyhow!(
            "The Miniserver is not connected. Try again in a moment."
        )));
    }
    Ok(())
}

/// The Miniserver can be told to change something: also no update and no
/// restart is under way.
pub(super) fn may_change(app: &App) -> Result<(), Failure> {
    if let Some(why) = app.upkeep.stops_changes() {
        return Err(refused(anyhow!(why)));
    }
    ready(app)
}

/// What to say yes to.
#[derive(Debug, Serialize)]
pub(super) struct Question {
    pub title: String,
    pub text: Vec<String>,
    pub yes: &'static str,
}

impl Question {
    pub fn new(yes: &'static str, title: String, text: impl Into<String>) -> Question {
        Question {
            title,
            text: vec![text.into()],
            yes,
        }
    }

    pub fn and(mut self, more: impl IntoIterator<Item = String>) -> Question {
        self.text.extend(more);
        self
    }
}

/// With a capital letter and a full stop. One that ends like a sentence is one
/// of ours already, and can start with a name.
pub(super) fn sentence(s: &str) -> String {
    let s = s.trim();
    let mut letters = s.chars();
    match letters.next() {
        Some(first) if !s.ends_with(['.', '!', '?']) => {
            format!("{}{}.", first.to_uppercase(), letters.as_str())
        }
        _ => s.to_string(),
    }
}
