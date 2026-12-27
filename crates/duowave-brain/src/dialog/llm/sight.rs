//! Which models see pictures (docs/plans/chat-attach.md, section 8). The service's own word comes first: DuoWave's
//! cloud gives it at the sign-in, OpenRouter, Mistral, Ollama and LM Studio with their lists of models (`told`), and it
//! is kept on the provider's row. Where a service says nothing the model's name decides, by the families known to take
//! pictures. A model of no known family is taken as blind: its chip says so, and it gets the picture's name and place.

use std::collections::HashMap;

use serde_json::Value;

use crate::config::DialogProvider;

/// Families whose every model sees pictures: the name (after the last `/`) starts with one of these.
const SEEING_STARTS: &[&str] = &[
    "claude-",
    "gpt-4o",
    "chatgpt-4o",
    "gpt-4.1",
    "gpt-4-turbo",
    "gpt-4-vision",
    "gpt-5",
    "gpt-6",
    "gpt-chat",
    "o3",
    "o4",
    "gemini",
    "gemma-3",
    "gemma3",
    "gemma-4",
    "gemma4",
    "llama-4",
    "llama4",
    "llava",
    "bakllava",
    "pixtral",
    "grok-4",
    "grok-vision",
    "minicpm-v",
    "moondream",
    "mistral-medium-3",
    "mistral-small-3.1",
    "mistral-small-3.2",
    "mistral-large-4",
    "mistral-5",
    "ministral-3",
    "kimi-vl",
    "kimi-k2.5",
    "kimi-k2.6",
    "kimi-k2.7",
    "kimi-k3",
    "qwen3.5",
    "qwen3.6",
    "qwen4",
    "glm-5v",
    "glm-5.4",
    "minimax-m3",
    "minimax-m4",
    "muse-",
    "hy4",
];

/// Claude before it saw, under whatever provider.
const OLD_CLAUDE: &[&str] = &["claude-2", "claude-instant", "claude-v"];

/// Marks inside a name that say a model sees: `qwen2.5-vl-7b`, `llama3.2-vision`, `glm-4.5v`.
const SEEING_MARKS: &[&str] = &["-vl", "vl-", "vision", "-omni", "4.5v", "4.6v", "4.1v"];

/// Never seeing though the name looks so: models that only make or read speech, or embed text.
const BLIND_MARKS: &[&str] = &["embed", "tts", "transcribe", "realtime", "audio", "search-preview", "gpt-5-nano-audio"];

/// Whether a model sees pictures by its name. `kind` — its provider's kind: Claude's own API serves only seeing models
/// from Claude 3 on, whatever their names.
pub fn sees_by_name(kind: DialogProvider, model: &str) -> bool {
    let lower = model.trim().to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    let name = name.split(':').next().unwrap_or(name);
    if name.is_empty() || BLIND_MARKS.iter().any(|mark| name.contains(mark)) {
        return false;
    }
    if OLD_CLAUDE.iter().any(|old| name.starts_with(old)) {
        return false;
    }
    kind == DialogProvider::Anthropic
        || SEEING_STARTS.iter().any(|start| name.starts_with(start))
        || SEEING_MARKS.iter().any(|mark| name.contains(mark))
}

/// What a service says of one model in its list: whether it takes pictures; None — the list does not say. Each in its
/// own words: OpenRouter's `architecture.input_modalities`, Mistral's `capabilities.vision`, Ollama's list of
/// `capabilities`, LM Studio's `type` (`vlm`, a model with vision).
pub fn told(model: &Value) -> Option<bool> {
    let names = |list: &Value, word: &str| list.as_array().map(|list| list.iter().any(|one| one == word));
    let modalities = model.pointer("/architecture/input_modalities").or_else(|| model.get("input_modalities"));
    modalities
        .and_then(|list| names(list, "image"))
        .or_else(|| model.pointer("/capabilities/vision").and_then(Value::as_bool))
        .or_else(|| model.get("capabilities").and_then(|list| names(list, "vision")))
        .or_else(|| match model.get("type").and_then(Value::as_str) {
            Some("vlm") => Some(true),
            Some("llm") => Some(false),
            _ => None,
        })
}

/// The models of `known` that see, by a service's list of them (`entries`): what it says of each (`told`), else the
/// model's name. None — the service says it of none, so there is nothing to keep.
pub fn seeing_in(kind: DialogProvider, known: &[String], entries: &[Value]) -> Option<Vec<String>> {
    let said: HashMap<&str, bool> = entries
        .iter()
        .filter_map(|model| {
            let id = model.get("id").or_else(|| model.get("name")).or_else(|| model.get("slug"))?.as_str()?;
            Some((id, told(model)?))
        })
        .collect();
    let sees = |model: &&String| said.get(model.as_str()).copied().unwrap_or_else(|| sees_by_name(kind, model));
    (!said.is_empty()).then(|| known.iter().filter(sees).cloned().collect())
}

/// The models a DuoWave answer says see pictures (`models[].capabilities.vision`), as kept on its row.
pub fn seeing_of(answer: &serde_json::Value) -> Vec<String> {
    answer
        .get("models")
        .and_then(serde_json::Value::as_array)
        .map(|models| {
            models
                .iter()
                .filter(|model| {
                    model.pointer("/capabilities/vision").and_then(serde_json::Value::as_bool) == Some(true)
                })
                .filter_map(|model| model.get("name").and_then(serde_json::Value::as_str))
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
                .take(200)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn known_families_see_and_the_rest_are_blind() {
        let open = DialogProvider::OpenAi;
        for seeing in [
            "gpt-4o-mini",
            "gpt-5.2",
            "openai/gpt-4.1",
            "anthropic/claude-sonnet-5-5",
            "google/gemini-3-flash",
            "qwen2.5-vl:7b",
            "llama3.2-vision:11b",
            "gemma3:12b",
            "z-ai/glm-4.5v",
            "meta-llama/llama-4-maverick",
            "anthropic/claude-fable-5.2",
            "openai/gpt-6.2-astra",
            "qwen3.5:9b",
            "moonshotai/kimi-k3.1-pro",
        ] {
            assert!(sees_by_name(open, seeing), "{seeing}");
        }
        for blind in [
            "deepseek-chat",
            "qwen3:8b",
            "llama3.1:8b",
            "gpt-3.5-turbo",
            "text-embedding-3-small",
            "glm-4.6",
            "anthropic/claude-2.1",
            "anthropic/claude-instant-1",
        ] {
            assert!(!sees_by_name(open, blind), "{blind}");
        }
        assert!(sees_by_name(DialogProvider::Anthropic, "claude-haiku-5-5"));
        assert!(sees_by_name(DialogProvider::Anthropic, "claude-fable-5-2"));
        assert!(!sees_by_name(DialogProvider::Anthropic, "claude-2.1"));
        assert!(!sees_by_name(DialogProvider::Echo, ""));
    }

    /// The service's word on each model, in the words of the four services whose lists have it, over the name's.
    #[test]
    fn a_services_list_says_which_of_its_models_see() {
        let open = DialogProvider::OpenAi;
        let known = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
        let openrouter = [
            json!({ "id": "new/unheard-of", "architecture": { "input_modalities": ["text", "image"] } }),
            json!({ "id": "openai/gpt-6.2-cyber", "architecture": { "input_modalities": ["text"] } }),
        ];
        let ids = known(&["new/unheard-of", "openai/gpt-6.2-cyber", "openai/gpt-4o", "nobody/words"]);
        assert_eq!(seeing_in(open, &ids, &openrouter).unwrap(), ["new/unheard-of", "openai/gpt-4o"]);
        let mistral = [
            json!({ "id": "one", "capabilities": { "vision": true, "completion_chat": true } }),
            json!({ "id": "two", "capabilities": { "vision": false } }),
        ];
        assert_eq!(seeing_in(open, &known(&["one", "two"]), &mistral).unwrap(), ["one"]);
        let ollama = [
            json!({ "name": "mine:7b", "capabilities": ["completion", "vision"] }),
            json!({ "name": "llava-cut:7b", "capabilities": ["completion", "tools"] }),
        ];
        assert_eq!(seeing_in(open, &known(&["mine:7b", "llava-cut:7b"]), &ollama).unwrap(), ["mine:7b"]);
        let lmstudio = [json!({ "id": "a", "type": "vlm" }), json!({ "id": "b", "type": "llm" })];
        assert_eq!(seeing_in(open, &known(&["a", "b"]), &lmstudio).unwrap(), ["a"]);
        // A list that says nothing of pictures leaves it to the names.
        let plain = [json!({ "id": "gpt-4o", "object": "model" })];
        assert_eq!(seeing_in(open, &known(&["gpt-4o"]), &plain), None);
        assert_eq!(told(&json!({ "id": "e", "type": "embeddings" })), None);
    }

    #[test]
    fn duowave_says_which_of_its_models_see() {
        let answer = json!({ "models": [
            { "name": "duowave-smart", "capabilities": { "vision": false } },
            { "name": "duowave-eyes", "capabilities": { "vision": true } },
            { "name": "duowave-fast" },
        ]});
        assert_eq!(seeing_of(&answer), ["duowave-eyes"]);
        assert!(seeing_of(&json!({})).is_empty());
    }
}
