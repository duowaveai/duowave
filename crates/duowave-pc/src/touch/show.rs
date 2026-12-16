//! «Покажи» and the try without presses (docs/plans/touch-ux.md, items 8 and 9): what kind of work a command makes,
//! the planner's tools for showing, and the marks on the layer.
//!
//! - **Show**: the pack's `screen.show` words at the command's start («покажи, где в Фигме сетка»). The planner's `act`
//!   moves, scrolls and waits only, and DuoWave's `mark` draws on the layer; nothing is pressed or typed, so nothing
//!   dangerous can be asked.
//! - **Try**: «Попробовать без нажатий» on the page. One planning round on the real screen; nothing it calls runs:
//!   each press becomes a mark «нажатие здесь», each text a label, and its words say what it would do.

use serde_json::{json, Map, Value};

use super::port::Mark;
use crate::dialog::llm::LlmTool;

/// What a screen work may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Acts: presses, types, asks before the dangerous.
    Do,
    /// Shows: moves, scrolls, marks; never presses or types.
    Show,
    /// One round planned and drawn, nothing done.
    Try,
}

/// Dexter's actions a showing work keeps: none presses a button or a key.
pub const SHOW_ACTIONS: &[&str] = &["move", "scroll", "wait"];
/// How many marks stay up at once.
pub const MARKS_MAX: usize = 5;
/// A mark's label, in characters.
const LABEL_MAX: usize = 60;

impl Mode {
    /// Show when the command begins with one of the packs' `screen.show` words, as a whole word.
    pub fn of(text: &str) -> Mode {
        Mode::of_words(text, &crate::talk::pack::words_of_all(|pack| pack.screen.show))
    }

    fn of_words(text: &str, words: &[&str]) -> Mode {
        let text = text.trim().to_lowercase();
        let shows = words.iter().any(|word| {
            let word = word.trim().to_lowercase();
            !word.is_empty()
                && text
                    .strip_prefix(&word)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(|c: char| !c.is_alphanumeric()))
        });
        if shows {
            Mode::Show
        } else {
            Mode::Do
        }
    }

    /// What the planner is told of its work, after its usual instructions.
    pub fn for_planner(self) -> Option<&'static str> {
        match self {
            Mode::Do => None,
            Mode::Show => Some(
                "This work only SHOWS. Never press or type anything: your act has move, scroll and wait only. Find \
                 what the person asks about (open its app with open_app when needed), then put up to 5 marks on it \
                 with `mark`, and call finish with one or two sentences saying where it is and how to reach it.",
            ),
            Mode::Try => Some(
                "This is a TRY: nothing you call runs. In this one answer call the tools of your next step as you \
                 would (act, type_text), each with its `line`; they are drawn on the screen for the person. Then call \
                 finish saying, in the person's language, what you would do and what would come next.",
            ),
        }
    }
}

/// The `act` schema with the actions of a showing work only.
pub fn show_schema(act: &Value) -> Value {
    let mut schema = act.clone();
    let Some(items) = schema.pointer_mut("/properties/actions/items") else { return schema };
    let mut kept = Vec::new();
    if let Some(mapping) = items.pointer_mut("/discriminator/mapping").and_then(Value::as_object_mut) {
        mapping.retain(|name, _| SHOW_ACTIONS.contains(&name.as_str()));
        kept = mapping.values().filter_map(Value::as_str).map(str::to_string).collect();
    }
    if let Some(one_of) = items.get_mut("oneOf").and_then(Value::as_array_mut) {
        one_of.retain(|choice| {
            choice.get("$ref").and_then(Value::as_str).is_some_and(|name| kept.iter().any(|k| k == name))
        });
    }
    schema
}

/// The first action of an act that a showing work may not play.
pub fn not_shown(input: &Map<String, Value>) -> Option<String> {
    input.get("actions")?.as_array()?.iter().find_map(|action| {
        let tool = action.get("tool").and_then(Value::as_str).unwrap_or("");
        (!SHOW_ACTIONS.contains(&tool)).then(|| tool.to_string())
    })
}

/// DuoWave's `mark`: a circle, an arrow, a frame or a label at a pixel of the last frame.
pub fn mark_tool() -> LlmTool {
    LlmTool {
        name: "mark".into(),
        description: "Draw a mark for the person on the screen, for 6 seconds, at pixels of the newest frame: a \
            circle around a point, an arrow pointing at it, a frame around an area (w, h), or a label. `label`: 1 to 4 \
            words in the person's language."
            .into(),
        parameters: json!({
            "type": "object",
            "properties": {
                "kind": {"type": "string", "enum": ["circle", "arrow", "frame", "label"]},
                "x": {"type": "number"},
                "y": {"type": "number"},
                "w": {"type": "number"},
                "h": {"type": "number"},
                "label": {"type": "string"}
            },
            "required": ["kind", "x", "y"]
        }),
    }
}

/// Pixels of a frame of `size` as fractions of the screen.
fn fraction(x: f64, y: f64, size: (u32, u32)) -> Option<(f64, f64)> {
    let (width, height) = (f64::from(size.0), f64::from(size.1));
    (width > 0.0 && height > 0.0 && x.is_finite() && y.is_finite())
        .then(|| ((x / width).clamp(0.0, 1.0), (y / height).clamp(0.0, 1.0)))
}

/// A way of `dx`, `dy` pixels from `at` (a fraction) as fractions, kept on the screen.
fn way(dx: f64, dy: f64, at: (f64, f64), size: (u32, u32)) -> Option<(f64, f64)> {
    (dx.is_finite() && dy.is_finite() && size.0 > 0 && size.1 > 0).then(|| {
        let (fx, fy) = (dx / f64::from(size.0), dy / f64::from(size.1));
        (fx.clamp(-at.0, 1.0 - at.0), fy.clamp(-at.1, 1.0 - at.1))
    })
}

fn label_of(text: &str) -> String {
    text.trim().chars().take(LABEL_MAX).collect()
}

/// A `mark` call as a mark; an error the planner reads.
pub fn mark_of(input: &Map<String, Value>, size: Option<(u32, u32)>) -> Result<Mark, String> {
    let kind = match input.get("kind").and_then(Value::as_str) {
        Some(kind @ ("circle" | "arrow" | "frame" | "label")) => kind,
        _ => return Err("error: kind is circle, arrow, frame or label".into()),
    };
    let number = |name: &str| input.get(name).and_then(Value::as_f64);
    let (Some(x), Some(y)) = (number("x"), number("y")) else { return Err("error: say x and y".into()) };
    let size = size.ok_or("error: no frame yet: call act with no actions first")?;
    let at = fraction(x, y, size).ok_or("error: x and y are pixels of the newest frame")?;
    let span = match kind {
        "frame" => {
            let (Some(w), Some(h)) = (number("w"), number("h")) else {
                return Err("error: a frame needs w and h".into());
            };
            way(w.abs(), h.abs(), at, size)
        }
        _ => None,
    };
    let label = input.get("label").and_then(Value::as_str).map(label_of).unwrap_or_default();
    Ok(Mark { kind: kind.into(), at: Some(at), span, label })
}

/// The marks a try draws for one planned call: a circle at each press, an arrow for a drag, a label for keys and text.
pub fn would(name: &str, input: &Map<String, Value>, size: Option<(u32, u32)>, press: &str, typed: &str) -> Vec<Mark> {
    let at = |x: Option<f64>, y: Option<f64>| x.zip(y).zip(size).and_then(|((x, y), size)| fraction(x, y, size));
    let number = |action: &Value, name: &str| action.get(name).and_then(Value::as_f64);
    match name {
        "type_text" => {
            let text = input.get("text").and_then(Value::as_str).unwrap_or("");
            vec![Mark::label(crate::talk::pack::fill(typed, &[("text", &label_of(text))]))]
        }
        "act" => input
            .get("actions")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|action| match action.get("tool").and_then(Value::as_str)? {
                "click" => Some(Mark {
                    kind: "circle".into(),
                    at: at(number(action, "x"), number(action, "y")),
                    span: None,
                    label: press.into(),
                }),
                "drag" => {
                    let from = at(number(action, "x"), number(action, "y"))?;
                    let dx = number(action, "to_x")? - number(action, "x")?;
                    let dy = number(action, "to_y")? - number(action, "y")?;
                    Some(Mark {
                        kind: "arrow".into(),
                        at: Some(from),
                        span: way(dx, dy, from, size?),
                        label: press.into(),
                    })
                }
                "key" => {
                    let keys: Vec<&str> = action.get("keys")?.as_array()?.iter().filter_map(Value::as_str).collect();
                    Some(Mark::label(keys.join("+")))
                }
                "pointer" => Some(Mark::label(label_of(action.get("instruction")?.as_str()?))),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Keeps the newest marks only.
pub fn keep(marks: &mut Vec<Mark>, more: Vec<Mark>) {
    marks.extend(more);
    let over = marks.len().saturating_sub(MARKS_MAX);
    marks.drain(..over);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn the_show_words_make_a_showing_work_only_as_a_whole_word_at_the_start() {
        let words = ["покажи", "где", "show me", "where"];
        assert_eq!(Mode::of_words("Покажи, где в Фигме сетка", &words), Mode::Show);
        assert_eq!(Mode::of_words("где кнопка экспорта", &words), Mode::Show);
        assert_eq!(Mode::of_words("Show me the export button", &words), Mode::Show);
        assert_eq!(Mode::of_words("показать письмо Анне", &words), Mode::Do);
        assert_eq!(Mode::of_words("открой почту и покажи письмо", &words), Mode::Do);
        assert_eq!(Mode::of_words("whereas", &words), Mode::Do);
    }

    #[test]
    fn every_pack_has_show_words_and_the_built_in_ones_make_a_show() {
        assert_eq!(Mode::of("покажи, где сетка"), Mode::Show);
        assert_eq!(Mode::of("show me where the grid is"), Mode::Show);
        assert_eq!(Mode::of("открой почту"), Mode::Do);
    }

    #[test]
    fn a_showing_works_act_has_no_press_and_no_key() {
        let mcp: Value = serde_json::from_str(include_str!("dexter_act_schema.json")).unwrap();
        let schema = show_schema(&mcp);
        let items = schema.pointer("/properties/actions/items").unwrap();
        let mut names: Vec<&String> =
            items.pointer("/discriminator/mapping").unwrap().as_object().unwrap().keys().collect();
        names.sort();
        assert_eq!(names, ["move", "scroll", "wait"]);
        assert_eq!(items["oneOf"].as_array().unwrap().len(), 3);
        let input = object(json!({"actions": [{"tool": "move", "x": 1, "y": 2}, {"tool": "click", "x": 1, "y": 2}]}));
        assert_eq!(not_shown(&input).as_deref(), Some("click"));
        assert_eq!(not_shown(&object(json!({"actions": [{"tool": "scroll", "x": 1, "y": 2, "notches": -3}]}))), None);
    }

    #[test]
    fn a_mark_is_read_in_fractions_of_the_screen() {
        let size = Some((1000, 500));
        let circle = mark_of(&object(json!({"kind": "circle", "x": 250, "y": 100, "label": "Сетка"})), size).unwrap();
        assert_eq!((circle.at, circle.label.as_str()), (Some((0.25, 0.2)), "Сетка"));
        let frame = mark_of(&object(json!({"kind": "frame", "x": 100, "y": 50, "w": 200, "h": 100})), size).unwrap();
        assert_eq!((frame.at, frame.span), (Some((0.1, 0.1)), Some((0.2, 0.2))));
        assert!(mark_of(&object(json!({"kind": "frame", "x": 1, "y": 1})), size).is_err());
        assert!(mark_of(&object(json!({"kind": "blink", "x": 1, "y": 1})), size).is_err());
        assert!(mark_of(&object(json!({"kind": "circle", "x": 1, "y": 1})), None).is_err());
    }

    #[test]
    fn a_try_draws_its_presses_drags_keys_and_text() {
        let size = Some((1000, 1000));
        let act = object(json!({"actions": [
            {"tool": "click", "x": 500, "y": 250},
            {"tool": "drag", "x": 100, "y": 100, "to_x": 300, "to_y": 100},
            {"tool": "key", "keys": ["cmd", "s"]},
            {"tool": "wait", "seconds": 1}
        ]}));
        let marks = would("act", &act, size, "Нажатие здесь", "Будет напечатано: {text}");
        assert_eq!(marks.len(), 3);
        assert_eq!(
            (marks[0].kind.as_str(), marks[0].at, marks[0].label.as_str()),
            ("circle", Some((0.5, 0.25)), "Нажатие здесь")
        );
        assert_eq!((marks[1].kind.as_str(), marks[1].span), ("arrow", Some((0.2, 0.0))));
        assert_eq!((marks[2].at, marks[2].label.as_str()), (None, "cmd+s"));
        let typed = would("type_text", &object(json!({"text": "Привет"})), size, "", "Будет напечатано: {text}");
        assert_eq!(typed[0].label, "Будет напечатано: Привет");
        let mut kept = Vec::new();
        keep(&mut kept, (0..7).map(|n| Mark::label(n.to_string())).collect());
        assert_eq!(kept.iter().map(|mark| mark.label.as_str()).collect::<Vec<_>>(), ["2", "3", "4", "5", "6"]);
    }
}
