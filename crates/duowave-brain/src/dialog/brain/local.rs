//! The thinking models on this computer (docs/plans/onboarding-computer.md, part C): Ollama and LM Studio answer at
//! their usual addresses, or not. The probe only asks them for their models — it adds no provider and keeps nothing —
//! so the first steps show the card «На этом компьютере» only when one of them is really there.

use std::time::Duration;

use serde::Serialize;
use serde_json::Value;

use super::presets::preset_of;

/// The local presets, in the order the panel offers them.
pub const LOCAL_PRESETS: &[&str] = &["ollama", "lmstudio"];

/// One more second than a loopback answer needs: a server that is not running refuses at once.
const PROBE_FOR: Duration = Duration::from_millis(1500);

/// A local server that answered, with the models it has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalBrain {
    pub preset: &'static str,
    pub title: &'static str,
    pub base_url: String,
    pub models: Vec<String>,
}

/// The model ids of an OpenAI-compatible `/models` answer (`{data: [{id}]}`), or Ollama's own `{models: [{name}]}`.
pub fn model_ids(answer: &Value) -> Vec<String> {
    let from = |list: &str, field: &str| -> Vec<String> {
        answer
            .get(list)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|model| model.get(field).and_then(Value::as_str))
            .map(str::to_string)
            .collect()
    };
    let data = from("data", "id");
    if data.is_empty() {
        from("models", "name")
    } else {
        data
    }
}

/// Asks the local presets at their addresses: the ones that answered with at least one model.
pub async fn probe() -> Vec<LocalBrain> {
    let mut found = Vec::new();
    for id in LOCAL_PRESETS {
        let Some(preset) = preset_of(id) else { continue };
        let Some(base_url) = preset.base_url else { continue };
        let url = format!("{}/models", base_url.trim_end_matches('/'));
        let answer = crate::utils::http::client().get(&url).timeout(PROBE_FOR).send().await;
        let Ok(response) = answer else { continue };
        if !response.status().is_success() {
            continue;
        }
        let Ok(body) = response.json::<Value>().await else { continue };
        let models = model_ids(&body);
        if !models.is_empty() {
            found.push(LocalBrain { preset: preset.id, title: preset.title, base_url: base_url.to_string(), models });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_models_are_read_from_an_openai_answer_and_from_ollamas_own() {
        let openai = serde_json::json!({"data": [{"id": "qwen3:8b"}, {"id": "llama3.2"}]});
        assert_eq!(model_ids(&openai), ["qwen3:8b", "llama3.2"]);
        let ollama = serde_json::json!({"models": [{"name": "gemma3"}]});
        assert_eq!(model_ids(&ollama), ["gemma3"]);
        assert!(model_ids(&serde_json::json!({"data": []})).is_empty());
    }

    #[test]
    fn the_local_presets_are_the_brains_own_and_local() {
        for id in LOCAL_PRESETS {
            let preset = preset_of(id).expect("a preset of the brain");
            assert!(preset.local, "{id}");
            assert!(preset.base_url.is_some_and(|url| url.contains("localhost")), "{id}");
        }
    }
}
