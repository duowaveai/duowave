//! Shadow without a second call of the model (docs/plans/thinking.md, §10): beside the live card Thinking builds the
//! card it would have sent, and after the turn checks the tools the model really called.
//!
//! - `hit`: every tool called was on the card — the same rounds with fewer tokens;
//! - `miss`: a tool called was only in a group of the catalog — one round more;
//! - `none`: no tool was called — the card was enough.
//!
//! So the hit rate, the tokens saved and the extra rounds are known before anyone hears the card. `recall` and `open`
//! are on every card, so they never miss.
//!
//! A reading at the door (docs/plans/sense-decision-models.md, stage Б5) is judged the same way, by groups: the
//! groups of tools it said the phrase needs against the groups of the tools the turn called. Nobody acts on what it
//! said yet: the numbers come first.

use super::line::{Line, Shadow};
use crate::dialog::sense_decisions::Extra;

/// The tools a turn called, in order, without the ones on every card.
pub fn called(line: &Line) -> Vec<String> {
    let mut called: Vec<String> = Vec::new();
    for call in line.rounds.iter().flat_map(|round| round.calls.iter()) {
        if matches!(call.as_str(), "recall" | "open" | "use") || called.contains(call) {
            continue;
        }
        called.push(call.clone());
    }
    called
}

/// How a card would have done on what was called.
pub fn judge(card: &[String], called: &[String]) -> &'static str {
    if called.is_empty() {
        "none"
    } else if called.iter().all(|tool| card.contains(tool)) {
        "hit"
    } else {
        "miss"
    }
}

/// The card's shadow entry for a turn's line.
pub fn card(variant: &str, tokens: u32, tools: Vec<String>, line: &Line) -> Shadow {
    let hit = judge(&tools, &called(line)).to_string();
    Shadow { part: "card".into(), variant: variant.into(), tokens, tools, hit, ..Shadow::default() }
}

/// A reading's shadow entry for a turn's line: the groups it read (`none` among them: words answer it) against the
/// groups of the tools called — `hit`: each was among the read ones, `miss`: one was not, `none`: no tool was called
/// —, and what it said of the open question and of whom the phrase is said to.
pub fn reading(model: &str, extra: &Extra, ms: u64, line: &Line) -> Shadow {
    let groups: Vec<String> = extra.groups.iter().map(|(group, _)| group.clone()).collect();
    let needed: Vec<&str> = called(line).iter().filter_map(|tool| super::catalog::line_of(tool)).collect();
    let hit = if needed.is_empty() {
        "none"
    } else if needed.iter().all(|group| groups.iter().any(|read| read == group)) {
        "hit"
    } else {
        "miss"
    };
    let mut decisions = Vec::new();
    if let Some((reply, p)) = &extra.reply {
        decisions.push(format!("reply {reply} {p:.2}"));
    }
    if let Some((for_us, p)) = &extra.for_us {
        decisions.push(format!("for_us {for_us} {p:.2}"));
    }
    Shadow {
        part: "reading".into(),
        variant: model.into(),
        tools: groups,
        hit: hit.into(),
        decisions,
        ms,
        ..Shadow::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::line::Round;
    use super::*;

    fn line(calls: &[&[&str]]) -> Line {
        Line {
            rounds: calls
                .iter()
                .map(|calls| Round { calls: calls.iter().map(|call| call.to_string()).collect(), ..Round::default() })
                .collect(),
            ..Line::default()
        }
    }

    #[test]
    fn a_card_hits_misses_or_is_not_needed() {
        let card: Vec<String> = ["get_weather", "set_timer", "recall"].map(String::from).to_vec();
        assert_eq!(judge(&card, &called(&line(&[&["get_weather"], &[]]))), "hit");
        assert_eq!(judge(&card, &called(&line(&[&["calendar_events"]]))), "miss");
        assert_eq!(judge(&card, &called(&line(&[&[]]))), "none");
        assert_eq!(judge(&card, &called(&line(&[&["recall"]]))), "none", "recall is on every card");
        assert_eq!(
            called(&line(&[&["get_weather", "get_weather"], &["open", "set_timer"]])),
            ["get_weather", "set_timer"]
        );
    }

    /// A reading's groups against the groups of the tools the turn called.
    #[test]
    fn a_reading_hits_or_misses_by_the_groups_of_the_tools_called() {
        let weather = super::super::catalog::builtin("weather").first().cloned().expect("the weather group has a tool");
        let extra = Extra {
            reply: Some(("yes".into(), 0.91)),
            for_us: Some(("us".into(), 0.99)),
            groups: vec![("weather".into(), 0.8), ("none".into(), 0.2)],
        };
        let entry = reading("lab/fake-1", &extra, 240, &line(&[&[weather.as_str()], &["recall"]]));
        assert_eq!((entry.part.as_str(), entry.variant.as_str(), entry.hit.as_str()), ("reading", "lab/fake-1", "hit"));
        assert_eq!((entry.tools.clone(), entry.ms), (vec!["weather".to_string(), "none".to_string()], 240));
        assert_eq!(entry.decisions, ["reply yes 0.91", "for_us us 0.99"]);
        // A tool of a group it did not name: a miss. A tool of no built-in group is an app's.
        let app = reading("lab/fake-1", &extra, 0, &line(&[&["some_app_tool"]]));
        assert_eq!(app.hit, "miss");
        let apps = Extra { groups: vec![("apps".into(), 0.7)], ..Extra::default() };
        assert_eq!(reading("lab/fake-1", &apps, 0, &line(&[&["some_app_tool"]])).hit, "hit");
        // No tool called: nothing to hit.
        assert_eq!(reading("lab/fake-1", &extra, 0, &line(&[&[]])).hit, "none");
        assert!(reading("lab/fake-1", &Extra::default(), 0, &line(&[&[]])).decisions.is_empty());
    }
}
