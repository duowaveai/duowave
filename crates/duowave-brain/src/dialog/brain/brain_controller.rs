//! «Мозг» в пульте: провайдеры моделей (готовые и свои, со своими ключами) и выбор быстрой и умной модели. Видит
//! всякий, кто видит подключения; ключи не уходят ни в один ответ — только «задан · …a1b2». Добавляет и меняет
//! провайдеров человек с правом подключений, выбирает модели — с правом моделей. Действует со следующего вопроса,
//! без перезапуска. Провайдер, у сервиса которого есть вход через аккаунт (OpenRouter), получает ключ входом
//! (src/oauth): «Войти через …» начинается здесь, возврат принимает /api/v1/oauth.

use std::sync::Arc;

use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::Router;
use serde_json::{json, Map, Value};

use super::brain_service::{BrainView, ProviderCheck, ProviderInput, ProviderView};
use crate::core::identity::permissions::{CONNECTORS_MANAGE, CONNECTORS_VIEW, MODELS_MANAGE, SETTINGS_EDIT};
use crate::core::identity::{Principal, PrincipalKind};
use crate::dialog::brain::BrainService;
use crate::oauth::{client_name, invite_code, Extra, OAuthService, SignInStart};
use crate::platform::http::{created, ok, ApiError, ApiResult, Body, Caller, Uses, Zone};
use crate::secrets::SecretsService;

pub fn routes<S: crate::dialog::RouteNeeds>() -> Router<S> {
    Router::new()
        .route("/api/v1/brain", get(view))
        .route("/api/v1/brain/providers", post(add))
        .route("/api/v1/brain/providers/{id}", patch(update).delete(remove))
        .route("/api/v1/brain/providers/{id}/check", post(check))
        .route("/api/v1/brain/providers/{id}/models", post(models))
        .route("/api/v1/brain/providers/{id}/decision-models", put(decision_models))
        .route("/api/v1/brain/providers/{id}/signin", post(sign_in))
        .route("/api/v1/brain/choice", put(choose))
        .route("/api/v1/brain/invite", put(invite))
        .route("/api/v1/brain/account/link", post(account_link))
        .route("/api/v1/brain/account/choice", put(account_choice))
        .route("/api/v1/brain/subscription", put(subscription_switch))
        .route("/api/v1/brain/local", get(local))
}

/// Ollama and LM Studio on this computer, asked only (docs/plans/onboarding-computer.md, part C): `{found: [{preset,
/// title, baseUrl, models}]}`. Nothing is added or kept.
pub async fn local(caller: Caller) -> ApiResult<Value> {
    caller.permitted(CONNECTORS_VIEW)?;
    Ok(ok(json!({ "found": super::local::probe().await })))
}

/// Keys are entered by people, never by a script's key.
fn person(principal: &Principal) -> Result<(), ApiError> {
    if principal.kind != PrincipalKind::User {
        return Err(ApiError::forbidden(crate::tr!(services::this_is_for)));
    }
    Ok(())
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

pub async fn view(Uses(brain): Uses<Arc<BrainService>>, caller: Caller) -> ApiResult<BrainView> {
    caller.permitted(CONNECTORS_VIEW)?;
    Ok(ok(brain.view()))
}

pub async fn add(
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<ProviderView> {
    person(caller.permitted(CONNECTORS_MANAGE)?)?;
    Ok(created(brain.add(&ProviderInput::from_value(body), caller.actor())?))
}

async fn update(
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<ProviderView> {
    person(caller.permitted(CONNECTORS_MANAGE)?)?;
    Ok(ok(brain.update(&id, &ProviderInput::from_value(body), caller.actor())?))
}

pub async fn remove(
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    person(caller.permitted(CONNECTORS_MANAGE)?)?;
    brain.remove(&id, caller.actor())?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

pub async fn check(
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<ProviderCheck> {
    caller.permitted(CONNECTORS_MANAGE)?;
    let check = brain.check(&id, body.get("model")).await?;
    // A provider's list just arrived: a fast cloud model may now be named exactly for the default backup.
    brain.keep_backup();
    Ok(ok(check))
}

pub async fn models(
    Uses(brain): Uses<Arc<BrainService>>,
    Uses(secrets): Uses<Arc<SecretsService>>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Value> {
    caller.permitted(CONNECTORS_MANAGE)?;
    match brain.models(&id).await {
        Ok(models) => {
            brain.keep_backup();
            Ok(ok(json!({"models": models})))
        }
        Err(error) => Err(match error.downcast::<ApiError>() {
            Ok(api) => api,
            // A plain failure is a 500, as Nest answered it; the log gets the reason without secrets.
            Err(error) => ApiError::internal(secrets.redact(&format!("models of {id}: {error:#}"))),
        }),
    }
}

/// The decision models a person adds to a provider by their names (docs/plans/sense-decision-models.md, stage А1):
/// `{models: ["tev1:1.1b", …]}`, the whole list as it is to be. A model server at home tells a decision model from no
/// other, so there they are named by hand. The names go in the body: they hold `/` and `:`.
async fn decision_models(
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<Value>,
) -> ApiResult<ProviderView> {
    person(caller.permitted(CONNECTORS_MANAGE)?)?;
    let names: Vec<String> = body
        .get("models")
        .and_then(Value::as_array)
        .map(|models| models.iter().filter_map(Value::as_str).map(str::to_string).collect())
        .unwrap_or_default();
    Ok(ok(brain.set_decision_models(&id, &names, caller.actor())?))
}

/// «Войти через …»: the service's page for the owner. The panel open on the gateway's own computer gets the browser
/// back by itself; from another device the page shows a code to paste — a return to localhost would not reach here.
///
/// DuoWave's takes more, all optional (an empty body is as before): `invite` — the invitation's code, kept for the
/// sign-ins that follow until one brings a key; `client` — this device's name for the key in the account.
pub async fn sign_in(
    Uses(brain): Uses<Arc<BrainService>>,
    Uses(oauth): Uses<Arc<OAuthService>>,
    caller: Caller,
    Path(id): Path<String>,
    Body(body): Body<SignInBody>,
) -> ApiResult<SignInStart> {
    person(caller.permitted(CONNECTORS_MANAGE)?)?;
    let extra =
        Extra { invite: invite_of(body.invite.as_deref())?, client: body.client.as_deref().and_then(client_name) };
    Ok(ok(brain.sign_in(&id, &oauth, caller.zone == Zone::Local, extra)?))
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct SignInBody {
    #[serde(default)]
    invite: Option<String>,
    #[serde(default)]
    client: Option<String>,
}

/// An invitation's code as given: trimmed, empty as none, one that is not a code refused in words.
fn invite_of(given: Option<&str>) -> Result<Option<String>, ApiError> {
    match given.map(str::trim).filter(|code| !code.is_empty()) {
        None => Ok(None),
        Some(code) if invite_code(code) => Ok(Some(code.to_string())),
        Some(_) => Err(ApiError::bad_request(crate::tr!(services::this_does_not))),
    }
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct InviteBody {
    #[serde(default)]
    pub code: Option<String>,
}

/// The invitation's code for DuoWave's next sign-in (`{code}`; null or empty forgets it). «Мозг» then says `invite`.
pub async fn invite(
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
    Body(body): Body<InviteBody>,
) -> ApiResult<BrainView> {
    person(caller.permitted(CONNECTORS_MANAGE)?)?;
    brain.set_invite(invite_of(body.code.as_deref())?.as_deref(), caller.actor())?;
    Ok(ok(brain.view()))
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct SwitchBody {
    #[serde(default)]
    enabled: Option<bool>,
}

/// DuoWave's subscription, turned on or off (`{enabled}`): a developer's option behind the taps on «Для
/// разработчиков», off until the subscription is checked (docs/plans/cloud-subscription.md, «The switch»).
pub async fn subscription_switch(
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
    Body(body): Body<SwitchBody>,
) -> ApiResult<BrainView> {
    caller.permitted(SETTINGS_EDIT)?;
    let on = body.enabled.ok_or_else(|| ApiError::field("enabled", "enabled: true or false"))?;
    brain.set_subscription(on, caller.actor())?;
    Ok(ok(brain.view()))
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkBody {
    #[serde(default)]
    name: String,
    #[serde(default)]
    return_url: Option<String>,
    #[serde(default)]
    lang: Option<String>,
    /// The use whose question the page answers (`agent`, `machine`…), when it was opened at one.
    #[serde(default, rename = "use")]
    usage: Option<String>,
}

/// A page of DuoWave's cabinet for the person's browser (docs/plans/cloud-subscription.md, stage 1): `name` is one of
/// the pages the account offers now (`plans`, `topup`, `manage`, `usage`), `returnUrl` is where the panel is, `lang`
/// its language. The answer is `{url}`, and the panel opens it. The gateway signs nobody in there and pays nothing:
/// the cabinet does both in its own way. `use` names the use whose question the page answers, when it was opened at
/// a budget's end (stage 3): the choice to buy is written down.
pub async fn account_link(
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
    Body(body): Body<LinkBody>,
) -> ApiResult<Value> {
    person(caller.permitted(CONNECTORS_VIEW)?)?;
    let usage = body.usage.as_deref().and_then(crate::core::account::Use::parse);
    let actor = caller.actor();
    let url =
        brain.account_link(&body.name, body.return_url.as_deref(), body.lang.as_deref(), usage, actor.as_ref())?;
    Ok(ok(json!({ "url": url })))
}

#[derive(Debug, Default, serde::Deserialize)]
pub struct ChoiceBody {
    #[serde(default, rename = "use")]
    usage: String,
    #[serde(default)]
    choice: String,
}

/// A person's answer at a budget's end (docs/plans/cloud-subscription.md, stage 3): `{use: agent | machine, choice:
/// own | wait}`. `own`: the tasks go on with the person's own key, «Запасная», until the budget has room again;
/// with no such key the answer is 409 in words, and the panel leads to choosing one. `wait`: the use waits. Whoever
/// may choose the models answers: the key that pays is the home's.
pub async fn account_choice(
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
    Body(body): Body<ChoiceBody>,
) -> ApiResult<BrainView> {
    person(caller.permitted(MODELS_MANAGE)?)?;
    let usage = crate::core::account::Use::parse(&body.usage)
        .ok_or_else(|| ApiError::field("use", crate::tr!(services::budget_asks_nothing)))?;
    let choice = crate::core::account::Choice::parse(&body.choice)
        .ok_or_else(|| ApiError::field("choice", crate::tr!(services::budget_asks_nothing)))?;
    brain.account_choose(usage, choice, caller.actor().as_ref())?;
    Ok(ok(brain.view()))
}

pub async fn choose(
    Uses(brain): Uses<Arc<BrainService>>,
    caller: Caller,
    Body(body): Body<Value>,
) -> ApiResult<BrainView> {
    caller.permitted(MODELS_MANAGE)?;
    Ok(ok(brain.choose(&object(body), caller.actor())?))
}
