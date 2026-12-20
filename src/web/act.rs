//! Switching a control from the pages. A person presses, so what is risky
//! asks first instead of being refused, as in `loxli tui`.

use anyhow::anyhow;
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Api, Failure, S, ai, control, outside, refused};
use crate::actions::Action;

#[derive(Deserialize)]
pub struct Body {
    /// As the assistant's `switch` takes it: on, off, mood, up, down, …
    action: String,
    #[serde(default)]
    value: Option<Value>,
    /// Only this lamp of a light
    #[serde(default)]
    lamp: Option<String>,
    /// The person said yes to something risky
    #[serde(default)]
    confirmed: bool,
}

pub async fn act(State(app): S, Path(uuid): Path<String>, Json(body): Json<Body>) -> Api {
    let c = control(&app, &uuid);
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let part = match &body.lamp {
        Some(lamp) => (c["subs"].as_array().into_iter().flatten())
            .find(|s| s["uuid"] == lamp.as_str())
            .cloned()
            .unwrap_or_default(),
        None => c.clone(),
    };
    if part.is_null() {
        return Err(Failure(
            StatusCode::NOT_FOUND,
            anyhow!("This control does not exist."),
        ));
    }
    if !app.hub.reachable() || app.saving.lock().unwrap().running {
        return Err(refused(anyhow!("The Miniserver is not connected.")));
    }
    let value = match &body.value {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(v) => v.to_string(),
    };
    let moods =
        (app.hub.value(&text(&part["states"]["moodList"]))).map_or_else(String::new, |v| text(&v));
    let action = ai::action(&text(&part["type"]), &body.action, value.trim(), &moods)
        .map_err(|_| refused(anyhow!("{} cannot do this.", text(&part["name"]))))?;
    if !body.confirmed && risky(&app, &c, &action) {
        return Err(Failure(
            StatusCode::PRECONDITION_REQUIRED,
            anyhow!("This may be a door, an alarm or a machine. Confirm to switch it."),
        ));
    }
    let name = text(&part["name"]);
    let room = (app.hub.house().json["rooms"]
        .as_array()
        .into_iter()
        .flatten())
    .find(|r| r["uuid"] == c["room"])
    .map(|r| text(&r["name"]));
    let command = action.to_cli(&name, room.as_deref());
    let id = text(&part["uuid"]);
    app.hub
        .with_client(move |lox| crate::blind::send(lox, &id, &name, &action))
        .await
        .map_err(refused)?;
    Ok(Json(json!({"ok": true, "command": command})))
}

/// Whether a person has to confirm it: what `actions.rs` calls risky, and a
/// plain switch whose name sounds like more than a lamp.
fn risky(app: &super::App, c: &Value, action: &Action) -> bool {
    let (typ, name) = (
        c["type"].as_str().unwrap_or_default(),
        c["name"].as_str().unwrap_or_default(),
    );
    // `On` stands for anything that a door opener could understand
    let plain = matches!(typ, "Switch" | "TimedSwitch" | "Pushbutton");
    app.hub.risky(c, &[action, &Action::On]) || plain && outside::careful(name)
}
