//! The panel's words in a language not built in (docs/plans/panel-languages.md, stage 1): a pack of kind `panel`, held
//! and refreshed as the speech packs are. Its JSON wraps one self-contained ES module, the language's dictionary:
//! `{language, version, format, status, module: "…export default {…}"}` (scripts/packs/bundle-language.mjs builds it
//! from `panel/src/i18n/locales/<code>/`). The panel imports it from here and lays it over English; ru and en are in
//! the panel's own build.
//!
//! - `GET /api/v1/language/panel/<code>.js` — open (the sign-in screen speaks the language too, and so do the apps'
//!   windows, frames of no origin): the module of the pack in use, 404 while there is none.
//! - `POST /api/v1/language/hold {language}` — open: a language a person chose in the panel is held from now on and
//!   its packs come at once. Only a language our server's index has panel words of: nothing else is fetched.

use axum::extract::Path;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::Value;

use super::packs::{self, Kind, Offered, Parsed, Spec};
use crate::platform::http::{ok, ApiError, ApiResult, Body};

/// The highest `panel` pack format this build reads.
pub const FORMAT: u32 = 1;

/// A module larger than this is refused: a language is a few hundred kilobytes.
const MAX_MODULE: usize = 4 * 1024 * 1024;

/// A `panel` pack as it is served.
pub struct Module {
    pub version: u64,
    pub source: String,
}

/// The `panel` kind's reader, in the process's packs; the gateway registers it at the start.
pub fn register() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| packs::register(Spec { kind: Kind::Panel, format: FORMAT, parse, check: None, built_in: &[] }));
}

#[derive(serde::Deserialize)]
struct File {
    version: u64,
    module: String,
}

fn parse(text: &str) -> Result<Parsed, String> {
    let file: File = serde_json::from_str(text).map_err(|error| error.to_string())?;
    if file.module.len() > MAX_MODULE {
        return Err(format!("the module is {} bytes, more than {MAX_MODULE}", file.module.len()));
    }
    let exports_default = file.module.contains("export default") || file.module.contains("as default");
    if !exports_default || has_import(&file.module) {
        return Err("the module is not one self-contained dictionary: no `export default`, or an import".into());
    }
    Ok(packs::leak(Module { version: file.version, source: file.module }))
}

/// Whether a module imports anything: a dictionary is self-contained, its helpers come from the panel.
fn has_import(source: &str) -> bool {
    source.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("import ") || line.starts_with("import{") || line.contains("import(")
    })
}

/// The panel's languages not built in: with a pack here, or on our server.
pub fn languages() -> Vec<Offered> {
    packs::global().of_kind(Kind::Panel)
}

pub fn routes<S: crate::platform::http::RouteState>() -> axum::Router<S> {
    axum::Router::new()
        .route("/api/v1/language/panel/{file}", axum::routing::get(module))
        .route("/api/v1/language/hold", axum::routing::post(hold))
}

async fn module(Path(file): Path<String>) -> Response {
    let Some(code) = file.strip_suffix(".js").and_then(super::normalize) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    register();
    match packs::current_static::<Module>(Kind::Panel, &code) {
        Some(module) => served(module),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The words as a script: an app's window, a frame of no origin, takes them across origins as it takes the panel's
/// own files (gateway/src/panel/controller.rs, `asset`).
fn served(module: &Module) -> Response {
    (
        [
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*".to_string()),
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8".to_string()),
            // The panel asks with `?v=<version>`: a newer pack is a new address.
            (header::CACHE_CONTROL, "no-cache".to_string()),
            (header::ETAG, format!("\"{}\"", module.version)),
        ],
        module.source.clone(),
    )
        .into_response()
}

async fn hold(Body(body): Body<Value>) -> ApiResult<Vec<Offered>> {
    let Some(code) = body.get("language").and_then(Value::as_str).and_then(super::normalize) else {
        return Err(ApiError::bad_request(crate::tr!(services::language_language_code)));
    };
    if !languages().iter().any(|offered| offered.code == code) {
        return Err(ApiError::not_found(crate::tr!(services::there_is_no_such_language)));
    }
    packs::hold(&code);
    Ok(ok(languages()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panel_pack_is_one_module_without_imports() {
        let pack = |module: &str| {
            serde_json::json!({"language": "de", "version": 3, "format": 1, "status": "draft", "module": module})
                .to_string()
        };
        assert!(parse(&pack("export default { common: { yes: 'Ja' } };")).is_ok());
        assert!(parse(&pack("const x = 1;")).is_err(), "no export default");
        assert!(parse(&pack("import x from './y';\nexport default x;")).is_err(), "an import");
        assert!(parse(&pack("export default await import('https://example.com/x.js');")).is_err(), "a dynamic import");
    }

    #[test]
    fn a_pack_is_served_as_a_module() {
        let packs = packs::Packs::new();
        packs.register(Spec { kind: Kind::Panel, format: FORMAT, parse, check: None, built_in: &[] });
        let text = serde_json::json!({"language": "de", "version": 2, "format": 1, "status": "draft",
            "module": "export default { common: { yes: 'Ja' } };"})
        .to_string();
        packs.offer(Kind::Panel, "de", &text).expect("taken");
        let module = packs.current::<&'static Module>(Kind::Panel, "de").expect("in use");
        assert_eq!(module.version, 2);
        assert_eq!(
            packs.of_kind(Kind::Panel),
            vec![Offered { code: "de".into(), status: packs::Status::Draft, here: true, version: Some(2) }]
        );
        let answer = served(&module);
        let header = |name| answer.headers()[name].to_str().unwrap().to_string();
        assert_eq!(header(header::CONTENT_TYPE), "text/javascript; charset=utf-8");
        assert_eq!(header(header::ACCESS_CONTROL_ALLOW_ORIGIN), "*", "an app's window has no origin");
    }
}
