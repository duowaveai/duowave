//! The transcript: who said what, and when on the meeting's clock.
//!
//! A meeting has two sides, one per track: [`Who::You`], the person at the computer (the microphone), and
//! [`Who::Others`], everyone on the other side of the call (what the computer plays); the recording cannot tell the
//! others apart. The program words the two (DuoWave: «Вы» and «Собеседники»).
//!
//! Times are milliseconds on the meeting's clock, the one the program times its frames on
//! ([`crate::meeting::Meeting::push`]): zero is when the recording was opened.

use std::collections::BTreeMap;

use duowave_hearing::heard::Heard;
use serde::{Deserialize, Serialize};

/// Who spoke: a track of the meeting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Who {
    /// The person at the computer: the microphone.
    You,
    /// The other side of the call, one person or many: what the computer plays.
    Others,
}

impl Who {
    pub const BOTH: [Who; 2] = [Who::You, Who::Others];

    /// Its name in files and in the index.
    pub fn as_str(self) -> &'static str {
        match self {
            Who::You => "you",
            Who::Others => "others",
        }
    }

    pub fn parse(name: &str) -> Option<Who> {
        match name {
            "you" => Some(Who::You),
            "others" => Some(Who::Others),
            _ => None,
        }
    }

    /// Its place in a pair of per-track values.
    pub(crate) fn index(self) -> usize {
        match self {
            Who::You => 0,
            Who::Others => 1,
        }
    }
}

/// A word with its time on the meeting's clock.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    /// As the recognizer wrote it, with the punctuation it put on.
    pub word: String,
    pub start_ms: u64,
    pub end_ms: u64,
}

/// One piece of speech recognised: a line of the transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Segment {
    /// Its number in the order pieces were recognised, from 0. It stays when the segment is trimmed, so a live
    /// transcript finds the line to change ([`crate::meeting::Event::Echo`]); the transcript's order is by time.
    pub id: u32,
    pub who: Who,
    /// From the first word's start to the last word's end; the piece's own span when the recognizer gives no times.
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    /// Each word's time; empty when the recognizer gives none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Word>,
    /// The language the recognizer heard, or the meeting's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
}

/// Seconds from a piece's start to milliseconds on the meeting's clock, inside the piece.
fn on_clock(seconds: f64, start_ms: u64, end_ms: u64) -> u64 {
    let offset = (seconds.max(0.0) * 1000.0).round();
    let offset = if offset.is_finite() { offset as u64 } else { 0 };
    start_ms.saturating_add(offset).min(end_ms)
}

impl Segment {
    /// What a recognizer heard in a piece that spans `start_ms..end_ms` of the meeting, as a segment: the words' times
    /// moved onto the meeting's clock and kept inside the piece, the language as a primary subtag (`language`: the
    /// meeting's, for a recognizer that does not say). None when nothing was said.
    pub fn from_heard(
        id: u32,
        who: Who,
        start_ms: u64,
        end_ms: u64,
        heard: Heard,
        language: Option<&str>,
    ) -> Option<Segment> {
        let text = heard.text.trim();
        if text.is_empty() {
            return None;
        }
        let mut words: Vec<Word> = heard
            .words
            .iter()
            .filter(|word| !word.word.trim().is_empty())
            .map(|word| {
                let start = on_clock(word.start, start_ms, end_ms);
                let end = on_clock(word.end, start_ms, end_ms).max(start);
                Word { word: word.word.trim().to_string(), start_ms: start, end_ms: end }
            })
            .collect();
        words.sort_by_key(|word| word.start_ms);
        let (start, end) = match words.first() {
            Some(first) => (first.start_ms, words.iter().map(|word| word.end_ms).max().unwrap_or(first.end_ms)),
            None => (start_ms, end_ms),
        };
        let language = heard
            .language
            .as_deref()
            .and_then(duowave_hearing::language::normalize)
            .or_else(|| language.and_then(duowave_hearing::language::normalize));
        Some(Segment { id, who, start_ms: start, end_ms: end, text: text.to_string(), words, language })
    }

    /// Whether it shares a moment with `from_ms..=to_ms`.
    pub fn overlaps(&self, from_ms: u64, to_ms: u64) -> bool {
        self.start_ms <= to_ms && from_ms <= self.end_ms
    }

    /// Its line in `transcript.jsonl`, the newline included.
    pub(crate) fn line(&self) -> Vec<u8> {
        let mut line = serde_json::to_vec(self).unwrap_or_default();
        line.push(b'\n');
        line
    }
}

/// A meeting's segments in the order of time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transcript {
    pub segments: Vec<Segment>,
}

impl Transcript {
    /// The segments sorted by time: by start, then end, then side, then number.
    pub fn new(mut segments: Vec<Segment>) -> Transcript {
        segments.sort_by_key(|segment| (segment.start_ms, segment.end_ms, segment.who, segment.id));
        Transcript { segments }
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// Where its last segment ends.
    pub fn end_ms(&self) -> u64 {
        self.segments.iter().map(|segment| segment.end_ms).max().unwrap_or(0)
    }

    /// The language most of the text is in (by characters), when the segments say any.
    pub fn language(&self) -> Option<String> {
        let mut amounts: BTreeMap<&str, usize> = BTreeMap::new();
        for segment in &self.segments {
            if let Some(language) = &segment.language {
                *amounts.entry(language).or_default() += segment.text.chars().count();
            }
        }
        amounts.into_iter().max_by_key(|&(_, amount)| amount).map(|(language, _)| language.to_string())
    }

    /// The transcript as `transcript.jsonl` keeps it: a segment a line.
    pub fn to_jsonl(&self) -> Vec<u8> {
        self.segments.iter().flat_map(Segment::line).collect()
    }

    /// The segments of a `transcript.jsonl`, in the file's order; a line that does not read (the last one, cut by a
    /// crash) is left out.
    pub fn read_lines(text: &str) -> Vec<Segment> {
        text.lines().filter_map(|line| serde_json::from_str(line.trim()).ok()).collect()
    }
}

#[cfg(test)]
mod tests {
    use duowave_hearing::heard::HeardWord;

    use super::*;

    fn word(text: &str, start: f64, end: f64) -> HeardWord {
        HeardWord { word: text.into(), start, end }
    }

    #[test]
    fn word_times_move_onto_the_meeting_s_clock_and_stay_inside_the_piece() {
        let heard = Heard {
            text: " Договор подпишем в пятницу. ".into(),
            language: Some("ru-RU".into()),
            language_by: None,
            words: vec![
                word("Договор", 0.31, 0.74),
                word("подпишем", 0.8, 1.3),
                word(" ", 1.3, 1.31),
                word("в", 1.35, 1.4),
                word("пятницу.", 1.42, 99.0),
            ],
        };
        let segment = Segment::from_heard(7, Who::Others, 61_000, 63_000, heard, Some("en")).unwrap();
        assert_eq!(segment.text, "Договор подпишем в пятницу.");
        assert_eq!((segment.id, segment.who), (7, Who::Others));
        assert_eq!(segment.words.len(), 4, "a blank word is no word");
        assert_eq!((segment.words[0].start_ms, segment.words[0].end_ms), (61_310, 61_740));
        assert_eq!(segment.words[3].end_ms, 63_000, "a time past the piece is cut to its end");
        assert_eq!((segment.start_ms, segment.end_ms), (61_310, 63_000));
        assert_eq!(segment.language.as_deref(), Some("ru"), "the recognizer's language comes first");
    }

    #[test]
    fn without_times_a_segment_spans_its_piece_and_nothing_said_is_no_segment() {
        let heard = Heard { text: "Hello.".into(), language: None, language_by: None, words: Vec::new() };
        let segment = Segment::from_heard(0, Who::You, 1_000, 2_500, heard, Some("en-GB")).unwrap();
        assert_eq!((segment.start_ms, segment.end_ms), (1_000, 2_500));
        assert_eq!(segment.language.as_deref(), Some("en"), "the meeting's language when the recognizer says none");
        assert!(Segment::from_heard(1, Who::You, 0, 1, Heard::default(), None).is_none());
        let blank = Heard { text: "  ".into(), ..Heard::default() };
        assert!(Segment::from_heard(1, Who::You, 0, 1, blank, None).is_none());
    }

    fn plain(id: u32, who: Who, start_ms: u64, text: &str, language: &str) -> Segment {
        Segment {
            id,
            who,
            start_ms,
            end_ms: start_ms + 500,
            text: text.into(),
            words: Vec::new(),
            language: Some(language.into()),
        }
    }

    #[test]
    fn a_transcript_runs_by_time_and_its_language_is_where_most_text_is() {
        let transcript = Transcript::new(vec![
            plain(0, Who::Others, 5_000, "Да, конечно, давайте так и сделаем.", "ru"),
            plain(1, Who::You, 1_000, "OK", "en"),
            plain(2, Who::You, 5_000, "Хорошо.", "ru"),
        ]);
        let order: Vec<u32> = transcript.segments.iter().map(|segment| segment.id).collect();
        assert_eq!(order, vec![1, 2, 0], "at the same moment the person's own line comes first");
        assert_eq!(transcript.language().as_deref(), Some("ru"));
        assert_eq!(transcript.end_ms(), 5_500);
        assert_eq!(Transcript::default().language(), None);
    }

    #[test]
    fn lines_read_back_and_a_line_cut_short_is_left_out() {
        let transcript = Transcript::new(vec![
            plain(0, Who::You, 0, "one", "en"),
            Segment {
                words: vec![Word { word: "two".into(), start_ms: 900, end_ms: 1_200 }],
                ..plain(1, Who::Others, 900, "two", "en")
            },
        ]);
        let mut bytes = transcript.to_jsonl();
        assert_eq!(Transcript::read_lines(std::str::from_utf8(&bytes).unwrap()), transcript.segments);
        bytes.extend_from_slice(br#"{"id":2,"who":"you","start_ms":3000,"end_ms":35"#);
        assert_eq!(Transcript::read_lines(std::str::from_utf8(&bytes).unwrap()), transcript.segments);
        assert_eq!(Who::parse(Who::Others.as_str()), Some(Who::Others));
    }
}
