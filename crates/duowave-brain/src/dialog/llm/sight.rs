//! Which models see pictures (docs/plans/chat-attach.md, section 8). DuoWave's cloud says it of each of its models
//! (`capabilities.vision`, kept on the provider's row); for every other provider the model's name decides, by the
//! families known to take pictures. A model not on the list is taken as blind: its chip says so, and it gets the
//! picture's name and place, as before.

use crate::config::DialogProvider;

/// Families whose every model sees pictures: the name (after the last `/`) starts with one of these.
const SEEING_STARTS: &[&str] = &[
    "claude-3",
    "claude-opus",
    "claude-sonnet",
    "claude-haiku",
    "gpt-4o",
    "chatgpt-4o",
    "gpt-4.1",
    "gpt-4-turbo",
    "gpt-4-vision",
    "gpt-5",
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
    "kimi-vl",
];

/// Marks inside a name that say a model sees: `qwen2.5-vl-7b`, `llama3.2-vision`, `glm-4.5v`.
const SEEING_MARKS: &[&str] = &["-vl", "vl-", "vision", "-omni", "4.5v", "4.6v", "4.1v"];

/// Never seeing though the name looks so: models that only make or read speech, or embed text.
const BLIND_MARKS: &[&str] = &["embed", "tts", "transcribe", "realtime", "audio", "search-preview", "gpt-5-nano-audio"];

/// Whether a model sees pictures by its name. `kind` — its provider's kind: Claude's own API serves only seeing models
/// from Claude 3 on.
pub fn sees_by_name(kind: DialogProvider, model: &str) -> bool {
    let lower = model.trim().to_ascii_lowercase();
    let name = lower.rsplit('/').next().unwrap_or(&lower);
    let name = name.split(':').next().unwrap_or(name);
    if name.is_empty() || BLIND_MARKS.iter().any(|mark| name.contains(mark)) {
        return false;
    }
    if kind == DialogProvider::Anthropic {
        return !name.starts_with("claude-2") && !name.starts_with("claude-instant");
    }
    SEEING_STARTS.iter().any(|start| name.starts_with(start)) || SEEING_MARKS.iter().any(|mark| name.contains(mark))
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
        ] {
            assert!(sees_by_name(open, seeing), "{seeing}");
        }
        for blind in ["deepseek-chat", "qwen3:8b", "llama3.1:8b", "gpt-3.5-turbo", "text-embedding-3-small", "glm-4.6"]
        {
            assert!(!sees_by_name(open, blind), "{blind}");
        }
        assert!(sees_by_name(DialogProvider::Anthropic, "claude-haiku-5-5"));
        assert!(sees_by_name(DialogProvider::Anthropic, "claude-fable-5-2"));
        assert!(!sees_by_name(DialogProvider::Anthropic, "claude-2.1"));
        assert!(!sees_by_name(DialogProvider::Echo, ""));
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
