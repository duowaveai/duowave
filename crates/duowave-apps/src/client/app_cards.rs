//! An app's card under its answer in the chat (docs/plans/landing-chat-tasks.md §4.3): when the step that answered a
//! request names an app (`RequestStep.app`) and the app shows a card on the desk (`contributes.panel.cards`), the hub
//! takes the card's parts as they are at that moment and writes a `result` line with `app` under the answer. An app
//! whose widget is an HTML window, or with a page of its own in the panel's menu, has no parts: its line has `app`
//! alone, and the panel gives it «Открыть». So does a personal app and an answer that was private: the chat is kept,
//! and what the app shows its own person is not for it (docs/plugins/AUTHORING.md, «Личные слова»).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use crate::core::events::{EventBus, GatewayEvent};
use crate::core::requests::{RequestStatus, RequestView};
use crate::plugins::runtime::CallKind;
use crate::plugins::PluginHost;
use crate::talk::chat::{Chat, RESULT};

/// How long the answer's line may take to stand in the chat: the chat writes it on the same event.
const ANSWER_WAIT: Duration = Duration::from_millis(300);
const ANSWER_TRIES: usize = 5;

/// Listens for the requests that end (inside a tokio runtime).
pub fn start(events: &EventBus, chat: Arc<Chat>, plugins: Arc<PluginHost>) {
    events.on("app-cards", move |event| {
        let GatewayEvent::RequestUpdated { request } = &*event else { return };
        let Some(app) = answered_by(request) else { return };
        let (chat, plugins, id, private) = (chat.clone(), plugins.clone(), request.id.clone(), request.private);
        tokio::spawn(async move {
            let Some(card) = card_of(&plugins, &app, private).await else { return };
            for _ in 0..ANSWER_TRIES {
                if chat.answer_kept(&id) {
                    chat.app_card_line(&id, card);
                    return;
                }
                tokio::time::sleep(ANSWER_WAIT).await;
            }
        });
    });
}

/// The app that answered a request: the last step that names one, of a request that was answered.
pub fn answered_by(request: &RequestView) -> Option<String> {
    if request.status != RequestStatus::Answered {
        return None;
    }
    request.steps.iter().rev().find_map(|step| step.app.clone())
}

/// The line's card of an app: its first desk card's parts, checked by the kit's rules, or the app alone when there is
/// only where to go. None: it has neither a card nor a place, or its card failed or broke the rules.
async fn card_of(plugins: &PluginHost, app: &str, private: bool) -> Option<Value> {
    let package = plugins.package(app)?;
    let manifest = &package.manifest;
    let first = manifest.cards_in(&[]).into_iter().next();
    let card = first.as_ref().filter(|_| !private && !manifest.personal);
    let Some(function) = card.and_then(|card| card.get("function")).and_then(Value::as_str) else {
        let page = manifest.has_page() && package.dir.join("panel.js").is_file();
        let somewhere = first.is_some() || page || manifest.window().is_some();
        return somewhere.then(|| json!({ "kind": RESULT, "parts": {}, "app": app }));
    };
    let parts = match plugins.call(app, function, json!({}), CallKind::Tool).await {
        Ok(parts) => parts,
        Err(error) => {
            tracing::info!(target: "chat", "{app}: its card is not under the answer: {error}");
            return None;
        }
    };
    let problems = crate::bus::cards::check(&parts);
    if !parts.is_object() || !problems.is_empty() {
        tracing::info!(target: "chat", "{app}: its card breaks the kit's rules: {}", problems.join("; "));
        return None;
    }
    let mut card = json!({ "kind": RESULT, "parts": parts, "app": app });
    if let Some(title) = first.as_ref().and_then(|card| card.get("title")).and_then(Value::as_str) {
        card["title"] = Value::String(title.chars().take(80).collect());
    }
    Some(card)
}
