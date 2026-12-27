//! What is said in a film or a recording, in lines with their times (docs/plans/chat-attach.md, section 10): for an
//! agent (mcp/agent_hears.rs) and for the chat's own model (mcp/look_at.rs). The apps' hearing is `hearing.rs`.
//!
//! - **By pieces.** The sound is read second by second, cut at its pauses, and each piece is recognised by itself: a
//!   recording of any length takes no more memory than its longest piece, and what the household says meanwhile is
//!   heard between two pieces, not after the film.
//! - **By parts.** A call has its limits, of words and of time. What it did not get to it names: the second to go on
//!   from.
//! - **Times.** A line is a sentence or two. An engine that tells each word's time gives them; for one that does not
//!   (GigaAM v4) a sentence ends at the silence nearest to where its letters end.
//! - **The language** is the one asked, else the engine hears it, each piece for itself: a film in two languages comes
//!   out in both. The household's own language is not told. A model that knows one language says so
//!   (`Said::only`): of speech in another it makes nonsense.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use duowave_dictation::pieces::{Cutter, Cutting, Piece};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::gateway::media::frames;
use crate::gateway::media::sound::{self, NoSound, RATE};
use crate::speech::asr::speech_recognizer::HEARS_WHICH;
use crate::speech::asr::{Heard, HeardWord};
use crate::speech::speech_service::FileEar;
use crate::speech::vad::vad_engine::VadEngine;

/// Pieces that failed one after another: the ear is gone, and the rest is left for another call.
const FAILED_MOST: usize = 3;
/// A piece shorter than this goes with the next one that follows it at once: a word by itself is heard worse.
const SHORT: f64 = 2.0;
/// The next one follows at once within this.
const FOLLOWS: f64 = 0.7;
/// A piece cut by force is cut again at its quietest place among its last seconds, not in the middle of a word.
const QUIET_WITHIN: f64 = 4.0;
/// A gap between two words that begins a new line.
const GAP: f64 = 0.7;
/// A line this long ends with its sentence.
const LINE: f64 = 1.5;

/// What is asked of a recording.
#[derive(Debug, Clone)]
pub struct Ask {
    pub from: f64,
    pub to: Option<f64>,
    /// The language spoken; none: the engine hears it.
    pub language: Option<String>,
    /// The letters of the lines after which the call ends.
    pub letters: usize,
    /// The time after which the call ends.
    pub wait: Duration,
}

/// A line of what is said: its times in seconds from the recording's start.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub from: f64,
    pub to: f64,
    pub text: String,
    /// Each word's own times; empty where the engine gives none.
    pub words: Vec<HeardWord>,
}

/// What was heard.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Said {
    pub lines: Vec<Line>,
    /// How long the recording is, when its header says.
    pub long: Option<f64>,
    /// The second it was heard up to.
    pub upto: f64,
    /// The second to go on from, when the call ended before the recording.
    pub rest: Option<f64>,
    /// The languages the engine heard, the first one first.
    pub languages: Vec<String>,
    /// The only language the model knows.
    pub only: Option<String>,
    /// Where nothing came of a piece that has speech in it.
    pub missed: Vec<(f64, f64)>,
}

/// A piece of the sound, its first sample's second.
struct Cut {
    from: f64,
    pcm: Vec<i16>,
}

impl Cut {
    fn to(&self) -> f64 {
        self.from + self.pcm.len() as f64 / f64::from(RATE)
    }
}

/// Where the sound is cut: at home between the sentences, for a line is a piece where the engine gives no words'
/// times; in a cloud coarser, for each piece is a request.
fn cutting(at_home: bool) -> Cutting {
    let (pause, longest) = if at_home { (300, 18) } else { (1_000, 26) };
    Cutting { pause: Duration::from_millis(pause), longest: Duration::from_secs(longest), ..Cutting::default() }
}

/// What is said in a file. An error is in words for a model.
pub async fn said_in(ear: &FileEar, file: &Path, ask: &Ask, cancel: &CancellationToken) -> Result<Said, String> {
    let (send, mut pieces) = mpsc::channel::<Cut>(2);
    let cutting = cutting(ear.at_home);
    // Out of time: read no further, even where nobody has spoken yet.
    let late = Arc::new(AtomicBool::new(false));
    let reading = {
        let (file, vad, late) = (file.to_path_buf(), ear.vad.clone(), late.clone());
        let (from, to) = (ask.from.max(0.0), ask.to);
        tokio::task::spawn_blocking(move || read(&file, from, to, vad.as_ref(), cutting, &send, &late))
    };
    let begun = Instant::now();
    let (mut said, mut letters) = (Said { upto: ask.from.max(0.0), ..Said::default() }, 0usize);
    let (mut failed, mut why) = (0usize, String::new());
    let language = ask.language.as_deref().unwrap_or(HEARS_WHICH);
    loop {
        let cut = tokio::select! {
            cut = pieces.recv() => cut,
            _ = tokio::time::sleep(ask.wait.saturating_sub(begun.elapsed())), if !late.load(Ordering::Relaxed) => {
                late.store(true, Ordering::Relaxed);
                continue;
            }
            _ = cancel.cancelled() => return Err("stopped".into()),
        };
        let Some(cut) = cut else { break };
        if failed >= FAILED_MOST || letters >= ask.letters || begun.elapsed() >= ask.wait {
            // What failed last is heard anew too, when the ear is back.
            let back = said.missed.len().saturating_sub(failed);
            said.rest = Some(said.missed.get(back).filter(|_| failed > 0).map_or(cut.from, |(from, _)| *from));
            said.missed.truncate(back);
            break;
        }
        let seconds = cut.pcm.len() as u64 / u64::from(RATE);
        let most = Duration::from_secs((seconds * 4).max(30));
        let heard = ear.recognizer.recognize_heard(&cut.pcm, RATE, Some(language), cancel);
        match tokio::time::timeout(most, heard).await {
            Ok(Ok(heard)) => {
                failed = 0;
                note_language(&mut said, &heard);
                let lines = lines_of(&cut, heard, &cutting);
                letters += lines.iter().map(|line| line.text.chars().count()).sum::<usize>();
                said.lines.extend(lines);
            }
            Ok(Err(_)) if cancel.is_cancelled() => return Err("stopped".into()),
            Ok(Err(error)) => {
                (failed, why) = (failed + 1, format!("{error:#}"));
                said.missed.push((cut.from, cut.to()));
            }
            Err(_) => {
                (failed, why) = (failed + 1, format!("no answer in {} seconds", most.as_secs()));
                said.missed.push((cut.from, cut.to()));
            }
        }
        said.upto = cut.to();
    }
    drop(pieces);
    let read = reading.await.map_err(|error| error.to_string())?;
    if said.lines.is_empty() && failed > 0 {
        return Err(format!("the home's hearing did not answer: {why}"));
    }
    match (read, said.rest) {
        (_, Some(rest)) => said.upto = rest,
        (Ok((end, whole)), None) => (said.upto, said.rest) = (end, (!whole).then_some(end)),
        (Err(error), None) if said.lines.is_empty() => return Err(in_words(&error)),
        // It broke on the way: what was heard before stands, up to there.
        (Err(_), None) => {}
    }
    let path = file.to_path_buf();
    said.long = tokio::task::spawn_blocking(move || frames::seconds(&path)).await.ok().flatten();
    Ok(said)
}

/// Why a file has no sound for the hearing, in words for a model.
pub fn in_words(error: &NoSound) -> String {
    match error {
        NoSound::Silent => "there is no sound in it: the film has no sound track".into(),
        NoSound::NoMeans => "this computer has nothing that reads the sound of such a file. A WAV of 16 bits it reads \
always"
            .into(),
        NoSound::Broken(why) => format!("its sound could not be read: {why}"),
    }
}

fn note_language(said: &mut Said, heard: &Heard) {
    if let Some(language) = heard.detected().filter(|_| !heard.text.trim().is_empty()) {
        if !said.languages.iter().any(|known| known == language) {
            said.languages.push(language.to_string());
        }
    }
    if let Some(only) = heard.model_language() {
        said.only = Some(only.to_string());
    }
}

/// Reads the sound and gives its pieces of speech, until nobody takes them or it is late. The second it came to, and
/// whether that is all that was asked.
fn read(
    file: &Path,
    from: f64,
    to: Option<f64>,
    vad: &dyn VadEngine,
    cutting: Cutting,
    send: &mpsc::Sender<Cut>,
    late: &AtomicBool,
) -> Result<(f64, bool), NoSound> {
    let mut sound = sound::open(file, from)?;
    let mut left = to.map(|to| ((to - from).max(0.0) * f64::from(RATE)).round() as usize);
    let mut cutter = Cutter::new(vad, cutting);
    let mut joined = Joined::new(from, cutting.longest);
    let give = |cuts: Vec<Cut>| cuts.into_iter().all(|cut| send.blocking_send(cut).is_ok());
    let (mut taken, mut whole) = (0usize, left == Some(0));
    while !whole && !send.is_closed() && !late.load(Ordering::Relaxed) {
        let Some(mut second) = sound.next_second()? else {
            whole = true;
            break;
        };
        if let Some(left) = left.as_mut() {
            second.truncate(*left);
            *left -= second.len();
            whole = *left == 0;
        }
        taken += second.len();
        for piece in cutter.push(&second) {
            if !give(joined.take(piece)) {
                return Ok((from, false));
            }
        }
    }
    let mut last = cutter.finish().map(|piece| joined.take(piece)).unwrap_or_default();
    last.extend(joined.rest());
    give(last);
    Ok((from + taken as f64 / f64::from(RATE), whole))
}

/// The cutter's pieces with those cut by force cut again where it is quietest: what is after that place goes with the
/// next one. A short piece goes with the next one too, when that follows at once.
struct Joined {
    from: f64,
    /// What waits for the next piece, and its first sample's place.
    tail: Option<(u64, Vec<i16>)>,
    longest: usize,
}

impl Joined {
    fn new(from: f64, longest: Duration) -> Joined {
        Joined { from, tail: None, longest: (longest.as_secs_f64() * f64::from(RATE)) as usize }
    }

    fn cut(&self, start: u64, pcm: Vec<i16>) -> Cut {
        Cut { from: self.from + start as f64 / f64::from(RATE), pcm }
    }

    fn take(&mut self, piece: Piece) -> Vec<Cut> {
        let mut cuts = Vec::new();
        let (mut start, mut pcm) = (piece.start, piece.pcm);
        let samples = |seconds: f64| (seconds * f64::from(RATE)) as usize;
        match self.tail.take() {
            Some((at, mut tail))
                if start <= at + (tail.len() + samples(FOLLOWS)) as u64
                    && tail.len() + pcm.len() <= self.longest + samples(QUIET_WITHIN) =>
            {
                // The silence between them, or the lead of the second that the first has already.
                let end = at + tail.len() as u64;
                tail.resize(tail.len() + start.saturating_sub(end) as usize, 0);
                tail.extend(pcm.drain(..).skip(end.saturating_sub(start) as usize));
                (start, pcm) = (at, tail);
            }
            Some((at, tail)) => cuts.push(self.cut(at, tail)),
            None => {}
        }
        if piece.forced {
            let at = quietest(&pcm);
            self.tail = Some((start + at as u64, pcm.split_off(at)));
        } else if pcm.len() < samples(SHORT) {
            self.tail = Some((start, pcm));
            return cuts;
        }
        cuts.push(self.cut(start, pcm));
        cuts
    }

    fn rest(&mut self) -> Option<Cut> {
        self.tail.take().map(|(at, tail)| self.cut(at, tail))
    }
}

/// The middle of the quietest tenth of a second among the last `QUIET_WITHIN` seconds.
fn quietest(pcm: &[i16]) -> usize {
    let (window, step) = (RATE as usize / 10, RATE as usize / 50);
    let begin = pcm.len().saturating_sub((QUIET_WITHIN * f64::from(RATE)) as usize);
    let loud = |at: usize| pcm[at..at + window].iter().map(|sample| i64::from(sample.unsigned_abs())).sum::<i64>();
    let places = (begin..pcm.len().saturating_sub(window)).step_by(step);
    places.min_by_key(|at| loud(*at)).map_or(pcm.len(), |at| at + window / 2)
}

/// The lines of one piece: by its words' times where there are any, else the piece itself, without its silence.
fn lines_of(cut: &Cut, heard: Heard, cutting: &Cutting) -> Vec<Line> {
    let text = heard.text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let words: Vec<HeardWord> = heard
        .words
        .into_iter()
        .map(|word| HeardWord { word: word.word, start: cut.from + word.start, end: cut.from + word.end })
        .collect();
    if let Some(lines) = by_words(text, &words) {
        return lines;
    }
    // The pause that ended it, but for a breath of it.
    let silence = cutting.pause.as_secs_f64() - 0.2;
    let to = (cut.to() - silence).max(cut.from + 0.1);
    let mut lines = Vec::new();
    let mut begins = cut.from;
    for (sentence, ends) in by_pauses(&cut.pcm, text) {
        let ends = ends.map_or(to, |ends| cut.from + ends);
        lines.push(Line { from: begins, to: ends, text: sentence.to_string(), words: Vec::new() });
        begins = ends;
    }
    lines
}

/// A text's sentences, each with its marks: after a mark comes a space and no small letter, or a letter of a script
/// without spaces.
fn sentences(text: &str) -> Vec<&str> {
    let (mut found, mut begins, mut letters) = (Vec::new(), 0, text.char_indices().peekable());
    while let Some((at, letter)) = letters.next() {
        let next = letters.peek().map(|(_, next)| *next);
        let after = at + letter.len_utf8();
        let ends = match letter {
            '。' | '！' | '？' => true,
            '.' | '!' | '?' | '…' => {
                next.is_none_or(char::is_whitespace)
                    && text[after..].trim_start().chars().next().is_none_or(|next| !next.is_lowercase())
            }
            _ => false,
        };
        if ends || next.is_none() {
            found.push(text[begins..after].trim());
            begins = after;
        }
    }
    found.retain(|sentence| !sentence.is_empty());
    found
}

/// The short silences inside a piece: the middle and the length of each, in seconds. None where something sounds under
/// the talk.
fn silences(pcm: &[i16]) -> Vec<(f64, f64)> {
    const FRAME: usize = RATE as usize / 50;
    let peaks: Vec<u16> =
        pcm.chunks(FRAME).map(|frame| frame.iter().map(|sample| sample.unsigned_abs()).max().unwrap_or(0)).collect();
    let mut sorted = peaks.clone();
    sorted.sort_unstable();
    let Some(loud) = sorted.get(sorted.len() * 9 / 10) else { return Vec::new() };
    let quiet = loud / 12;
    let (mut found, mut run) = (Vec::new(), 0usize);
    for (n, peak) in peaks.iter().enumerate() {
        if *peak <= quiet {
            run += 1;
            continue;
        }
        // At least 0.12 s, and not the silence it begins with.
        if run >= 6 && run < n {
            found.push(((n as f64 - run as f64 / 2.0) / 50.0, run as f64 / 50.0));
        }
        run = 0;
    }
    found
}

/// The sentences of a piece, each with the second it ends at, for an engine that gives no times: a sentence ends at the
/// silence nearest to where its letters end. One that has none there goes with the next. The last has no second: it
/// ends with the piece.
fn by_pauses<'a>(pcm: &[i16], text: &'a str) -> Vec<(&'a str, Option<f64>)> {
    let sentences = sentences(text);
    let silences = silences(pcm);
    let long = pcm.len() as f64 / f64::from(RATE);
    let letters = |text: &str| text.chars().count() as f64;
    let mut left = letters(text);
    let (mut lines, mut begins, mut at) = (Vec::new(), 0usize, 0.0);
    let place = |sentence: &str| sentence.as_ptr() as usize - text.as_ptr() as usize;
    for (n, sentence) in sentences.iter().enumerate() {
        let upto = place(sentence) + sentence.len();
        if n + 1 == sentences.len() {
            break;
        }
        let share = letters(&text[begins..upto]) / left;
        let ends = at + (long - at) * share;
        let near = 0.5 + (ends - at) * 0.3;
        let miss = |silence: &(f64, f64)| (silence.0 - ends).abs() - silence.1;
        let nearest = silences
            .iter()
            .filter(|(middle, _)| *middle > at + 0.3 && (middle - ends).abs() <= near)
            .min_by(|a, b| miss(a).total_cmp(&miss(b)));
        if let Some((middle, _)) = nearest {
            lines.push((text[begins..upto].trim(), Some(*middle)));
            left -= letters(&text[begins..upto]);
            (begins, at) = (upto, *middle);
        }
    }
    lines.push((text[begins..].trim(), None));
    lines
}

/// The text in lines at its sentences and its gaps. None: there are no times, or the words are not the text's.
fn by_words(text: &str, words: &[HeardWord]) -> Option<Vec<Line>> {
    let mut lines: Vec<Line> = Vec::new();
    // Where the line being made begins in the text, and where its last word ends.
    let (mut begins, mut at, mut line): (usize, usize, Vec<HeardWord>) = (0, 0, Vec::new());
    for (n, word) in words.iter().enumerate() {
        let found = at + text[at..].find(word.word.trim())?;
        at = found + word.word.trim().len();
        line.push(word.clone());
        let next = words.get(n + 1);
        // The marks after the word belong to it.
        let upto = match next {
            Some(next) => at + text[at..].find(next.word.trim())?,
            None => text.len(),
        };
        let first = line.first().map_or(word.start, |first| first.start);
        let ends = text[begins..upto].trim_end().ends_with(['.', '!', '?', '…', '。', '！', '？']);
        let gap = next.is_some_and(|next| next.start - word.end >= GAP);
        if next.is_none() || gap || (ends && word.end - first >= LINE) {
            let words = std::mem::take(&mut line);
            lines.push(Line { from: first, to: word.end, text: text[begins..upto].trim().to_string(), words });
            begins = upto;
        }
    }
    (!lines.is_empty()).then_some(lines)
}

/// A second as people read it, to a tenth: `0:03.2`, `1:02:03.0`.
pub fn clock(seconds: f64) -> String {
    let tenths = (seconds.max(0.0) * 10.0).round() as u64;
    let (whole, tenth) = (tenths / 10, tenths % 10);
    match whole / 3600 {
        0 => format!("{}:{:02}.{tenth}", whole / 60, whole % 60),
        hours => format!("{hours}:{:02}:{:02}.{tenth}", whole / 60 % 60, whole % 60),
    }
}

impl Said {
    /// It in words for a model: what of the recording was heard, the lines with their times, and what to know of them.
    /// `each_word`: with the time of each word; `on`: how the rest is asked for, with the second.
    pub fn in_words(&self, title: &str, ask: &Ask, each_word: bool, on: impl Fn(f64) -> String) -> String {
        let long = self.long.map(|long| format!(", {} long", clock(long))).unwrap_or_default();
        let mut parts = vec![format!(
            "What is said in «{title}»{long}, heard from {} to {}:",
            clock(ask.from),
            clock(self.upto.max(ask.from))
        )];
        if self.lines.is_empty() {
            parts.push("No speech was found there: music, noises or silence.".into());
        }
        for line in &self.lines {
            parts.push(format!("[{}–{}] {}", clock(line.from), clock(line.to), line.text));
            if each_word && !line.words.is_empty() {
                let words = line.words.iter().map(|word| format!("{} {:.2}–{:.2}", word.word, word.start, word.end));
                parts.push(format!("  {}", words.collect::<Vec<_>>().join(" | ")));
            }
        }
        let mut notes = Vec::new();
        if each_word && !self.lines.is_empty() && self.lines.iter().all(|line| line.words.is_empty()) {
            notes.push("The home's hearing gives no time of each word, only of the lines.".to_string());
        }
        if let Some(only) = &self.only {
            notes.push(format!(
                "The home's hearing knows one language only ({only}): speech in another comes out as nonsense. If the \
lines read so, say it, and do not guess what was said."
            ));
        }
        if self.languages.len() > 1 {
            notes.push(format!("Languages heard: {}.", self.languages.join(", ")));
        }
        for (from, to) in &self.missed {
            notes.push(format!("Not heard, the hearing failed there: {}–{}.", clock(*from), clock(*to)));
        }
        if let Some(rest) = self.rest {
            notes.push(on(rest));
        }
        parts.extend(notes);
        parts.join("\n")
    }

    /// What the event log keeps of it (`kinds::FILE_HEARD`): never the words.
    pub fn event(&self, ask: &Ask, at_home: bool, chars_of: &Path) -> serde_json::Value {
        let kind = chars_of.extension().map(|kind| kind.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        serde_json::json!({
            "from": ask.from.round(), "to": self.upto.round(), "lines": self.lines.len(), "kind": kind,
            "place": if at_home { "home" } else { "cloud" },
        })
    }
}

/// The file of a recording and what it is called.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub title: String,
    pub file: PathBuf,
}

/// Who hears, for those who hold the speech service weakly.
pub type Speech = std::sync::Weak<crate::speech::SpeechService>;

/// Who may hear a recording now. An error is in words for a model.
pub fn ear_for(speech: Option<Arc<crate::speech::SpeechService>>, may_leave: bool) -> Result<FileEar, String> {
    let speech = speech.filter(|speech| speech.recognizes());
    let speech = speech.ok_or(NO_HEARING)?;
    // With an ear of its own none ready is no matter of folders (26.12: a recording sent to the chat was told to be in
    // a closed one, «send it here»).
    let why = if may_leave || speech.at_home() { NO_HEARING } else { CLOSED };
    speech.file_ear(may_leave).ok_or_else(|| why.to_string())
}

/// Nobody hears in this home now.
pub const NO_HEARING: &str = "the home has no hearing now: speech recognition is off or not ready. Say so plainly";

/// The home hears in a cloud only, and the recording may not go there.
pub const CLOSED: &str =
    "the home's hearing is in a cloud now, and the file's folder is closed to it. The person opens \
the folder in «Папки»";

#[cfg(test)]
#[path = "said_tests.rs"]
pub(crate) mod tests;
