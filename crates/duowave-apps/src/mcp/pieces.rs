//! The things in a server's answer beside its words (docs/plans/show-in-chat.md, section 1): pictures, sounds, films and
//! documents, given to the home's store of pieces (`talk/given.rs`). In the words the model reads, each is named by its
//! id, so it can be shown in the chat.
//!
//! `image` and `audio` with their bytes, a `resource` with bytes, and a `resource_link` to a file on this computer when
//! the server is a program of this computer (`local.rs`). A link of the web stays an address in the words.

use std::sync::Arc;

use serde_json::Value;

use super::mcp_tools::ToolCallResult;
use crate::dialog::llm::LlmPicture;
use crate::talk::given::{Given, Piece, Whose, A_CALL};

/// What was taken of an answer.
#[derive(Debug, Default)]
pub struct Taken {
    pub pieces: Vec<Piece>,
    /// Its pictures made small, for a model that sees; empty when nobody asked for them.
    pub pictures: Vec<LlmPicture>,
    /// Each piece's place in the answer with the words that stand for it.
    pub words: Vec<(usize, String)>,
}

/// Where a piece's bytes are.
enum Found {
    Bytes(Vec<u8>),
    File(std::path::PathBuf),
}

/// A thing of the answer: its place there, its bytes and its server's name for it.
struct Thing {
    at: usize,
    found: Found,
    named: Option<String>,
}

/// Holds what the answer brought. `see`: a model may look at the pictures. `since`: the call's beginning, ms, for a
/// server that is a program of this computer: only such a one may name a file here.
pub async fn take(given: Arc<Given>, result: &ToolCallResult, whose: Whose, see: bool, since: Option<u64>) -> Taken {
    if result.is_error {
        return Taken::default();
    }
    let things = things_of(result, since);
    if things.is_empty() {
        return Taken::default();
    }
    let held = move || {
        let mut taken = Taken::default();
        for thing in things {
            let bytes = match thing.found {
                Found::Bytes(bytes) => bytes,
                Found::File(place) => match std::fs::read(&place) {
                    Ok(bytes) => bytes,
                    Err(_) => continue,
                },
            };
            let Some(piece) = given.hold(&bytes, thing.named.as_deref(), &whose) else { continue };
            taken.pictures.extend(see.then(|| given.for_model(&piece)).flatten());
            taken.words.push((thing.at, piece.words()));
            taken.pieces.push(piece);
        }
        taken
    };
    tokio::task::spawn_blocking(held).await.unwrap_or_default()
}

fn things_of(result: &ToolCallResult, since: Option<u64>) -> Vec<Thing> {
    let text = |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    let mut things = Vec::new();
    for (at, item) in result.content.iter().enumerate() {
        let found = match item.get("type").and_then(Value::as_str) {
            Some("image" | "audio") => text(item, "data").and_then(|data| decoded(&data)).map(|bytes| (bytes, None)),
            Some("resource") => item.get("resource").and_then(|resource| {
                let bytes = decoded(&text(resource, "blob")?)?;
                Some((bytes, text(resource, "name").or_else(|| text(resource, "uri"))))
            }),
            _ => None,
        };
        let thing = match found {
            Some((bytes, named)) => Some(Thing { at, found: Found::Bytes(bytes), named }),
            None => since.and_then(|since| {
                let link = item.get("type").and_then(Value::as_str) == Some("resource_link");
                let place = super::local_file::of(&text(item, "uri").filter(|_| link)?, since)?;
                let named = place.file_name().map(|name| name.to_string_lossy().to_string());
                Some(Thing { at, found: Found::File(place), named })
            }),
        };
        things.extend(thing);
        if things.len() == A_CALL {
            break;
        }
    }
    things
}

/// Base64 as servers write it: in lines, with or without its end marks. None: it does not read.
fn decoded(data: &str) -> Option<Vec<u8>> {
    use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig};
    use base64::engine::DecodePaddingMode;
    use base64::Engine;
    // Nothing bigger than a held piece may be: not decoded at all.
    if data.len() as u64 > crate::talk::given::Limits::COMPUTER.each * 3 / 2 {
        return None;
    }
    let config = GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent);
    let plain: String = data.chars().filter(|sign| !sign.is_whitespace()).collect();
    GeneralPurpose::new(&base64::alphabet::STANDARD, config).decode(plain).ok().filter(|bytes| !bytes.is_empty())
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use serde_json::json;

    use super::*;
    use crate::mcp::mcp_tools::{result_text_with, RESULT_LIMIT};
    use crate::talk::given::Limits;

    fn png() -> String {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(4, 2).write_to(&mut out, image::ImageFormat::Png).unwrap();
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    }

    fn whose() -> Whose {
        Whose { owner: "p1".into(), thread: None, from: Some("Blender".into()) }
    }

    async fn taken(content: Value) -> (Taken, ToolCallResult) {
        let dir = tempfile::tempdir().unwrap();
        let given = Arc::new(Given::new(dir.path().join("given"), Limits::COMPUTER));
        let result = ToolCallResult::from_json(&json!({ "content": content }));
        (take(given, &result, whose(), true, None).await, result)
    }

    #[tokio::test]
    async fn a_picture_is_named_in_the_words_whole_after_a_long_text() {
        let long = "а".repeat(RESULT_LIMIT + 50);
        let content = json!([
            { "type": "image", "data": png(), "mimeType": "text/plain" },
            { "type": "text", "text": long },
        ]);
        let (took, result) = taken(content).await;
        assert_eq!((took.pieces.len(), took.pictures.len()), (1, 1));
        let words = result_text_with(&result, RESULT_LIMIT, &took.words).content;
        assert!(words.ends_with(&took.pieces[0].words()) && words.contains("(обрезано)"), "{words}");
        assert!(!words.contains("[картинка]"));
        assert_eq!((took.pieces[0].wide, took.pieces[0].high), (Some(4), Some(2)));
    }

    #[tokio::test]
    async fn what_does_not_read_stays_a_word_and_only_so_many_are_held() {
        let broken = json!([{ "type": "image", "data": "%%%", "mimeType": "image/png" }]);
        let (took, result) = taken(broken).await;
        assert!(took.pieces.is_empty());
        assert_eq!(result_text_with(&result, RESULT_LIMIT, &took.words).content, "[картинка]");
        let nine: Vec<Value> = (0..9).map(|_| json!({ "type": "image", "data": png() })).collect();
        assert_eq!(taken(json!(nine)).await.0.pieces.len(), A_CALL);
        let blob =
            json!([{ "type": "resource", "resource": { "uri": "mail://1/отчёт.txt", "blob": "0J/RgNC40LLQtdGC" } }]);
        let (took, _) = taken(blob).await;
        assert_eq!(took.pieces[0].name, "отчёт.txt");
    }
}
