//! How a thing is known (docs/plans/course-and-lessons.md, section 2): every event and every memory record says
//! whether a person said it, the hub saw it, a system told it about itself, a model guessed it, or it came with a
//! package.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    /// A person said or typed it.
    Said,
    /// The hub saw it: a tool's output, a hook's event, a file that changed.
    Seen,
    /// A system said it about itself: its state, its spend, its retelling of its thinking.
    Told,
    /// A model inferred it: «Чутьё»'s and the router's choices, a summary, a lesson before review.
    Guessed,
    /// It came with a package.
    Given,
}

impl How {
    pub const ALL: [How; 5] = [How::Said, How::Seen, How::Told, How::Guessed, How::Given];

    pub fn as_str(self) -> &'static str {
        match self {
            How::Said => "said",
            How::Seen => "seen",
            How::Told => "told",
            How::Guessed => "guessed",
            How::Given => "given",
        }
    }

    pub fn parse(text: &str) -> Option<How> {
        How::ALL.into_iter().find(|how| how.as_str() == text)
    }

    /// A memory record's `source` as how it is known: what a person said by voice or in the panel is `said`, what came
    /// with a package `given`, what a model wrote or the night inferred `guessed`. No new column: this one mapping.
    pub fn of_memory_source(source: &str) -> How {
        match source {
            "voice" | "panel" => How::Said,
            "package" => How::Given,
            _ => How::Guessed,
        }
    }
}

impl std::fmt::Display for How {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_memory_sources_map() {
        for how in How::ALL {
            assert_eq!(How::parse(how.as_str()), Some(how));
            assert_eq!(serde_json::to_value(how).unwrap(), serde_json::json!(how.as_str()));
        }
        assert_eq!(How::parse("maybe"), None);
        assert_eq!(How::of_memory_source("voice"), How::Said);
        assert_eq!(How::of_memory_source("panel"), How::Said);
        assert_eq!(How::of_memory_source("package"), How::Given);
        for source in ["model", "extract", "reflection", "anything"] {
            assert_eq!(How::of_memory_source(source), How::Guessed, "{source}");
        }
    }
}
