//! A line: the sound of a phrase goes to a recognizer while it is said, so its words show as one speaks, and once it
//! ends they are settled almost at once (docs/plans/audio-providers.md, stage 3).
//!
//! Who listens says where a phrase ends: the pace of a talk is ours, not the recognizer's. A line that breaks, or is
//! late, loses nothing: who listens holds the phrase's sound, as for any recognizer, and gives it whole to the
//! recognizer by phrase ([`crate::recognizer::Recognizer::recognize`]).
//!
//! Who listens by loudness alone gives the line a model that knows a voice ([`Line::once_voiced`]): a door that slams
//! is not sent to a cloud.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot, watch};

use crate::heard::Heard;
use crate::vad::vad_engine::{VadEngine, VadStream};
use crate::SAMPLE_RATE;

/// How long the words of a phrase that is over may take. Later than this it is recognized whole.
pub const SETTLES_IN: Duration = Duration::from_secs(3);
/// Less speech than this in a phrase is no voice yet: 90 ms, as a piece of a dictation has it.
const LEAST_SPEECH: usize = SAMPLE_RATE as usize * 90 / 1000;
/// The sound before the first speech that goes with it.
const LEAD_IN: usize = SAMPLE_RATE as usize * 300 / 1000;

/// One ear's line. Dropped with the ear, it is closed.
pub struct Line {
    orders: mpsc::UnboundedSender<Order>,
    said: watch::Receiver<(u64, String)>,
    /// Phrases that are over.
    over: u64,
    /// How much of the open phrase has gone.
    gone: usize,
    /// The words of the open phrase so far.
    open: String,
    /// The last words of each phrase that is over and not known yet, the earliest first.
    waiting: VecDeque<String>,
    /// Holds a phrase back until there is a voice in it.
    voice: Option<Voice>,
}

/// Where the voice begins in the open phrase.
struct Voice {
    vad: Arc<dyn VadEngine>,
    stream: Box<dyn VadStream>,
    looked: usize,
    speech: usize,
    from: usize,
}

impl Voice {
    fn new(vad: Arc<dyn VadEngine>) -> Voice {
        Voice { stream: vad.create_stream(), vad, looked: 0, speech: 0, from: 0 }
    }

    /// Where the phrase begins for the recognizer, once there is a voice in it.
    fn begins(&mut self, phrase: &[i16]) -> Option<usize> {
        let window = self.vad.window_samples().max(1);
        while self.speech < LEAST_SPEECH {
            let sound = phrase.get(self.looked..self.looked + window)?;
            let sound: Vec<f32> = sound.iter().map(|&sample| f32::from(sample) / 32768.0).collect();
            if self.stream.probability(&sound).is_ok_and(|chance| chance >= 0.5) {
                if self.speech == 0 {
                    self.from = self.looked.saturating_sub(LEAD_IN);
                }
                self.speech += window;
            }
            self.looked += window;
        }
        Some(self.from)
    }
}

/// What the recognizer at the other end is told.
pub enum Order {
    /// More sound of the phrase, 16 kHz mono. The first after an end begins the next phrase.
    Sound(Vec<i16>),
    /// The phrase is over. Its words go here once they are settled, or why there are none.
    End(oneshot::Sender<anyhow::Result<Heard>>),
}

/// The recognizer's end of a line.
pub struct Hearing {
    orders: mpsc::UnboundedReceiver<Order>,
    words: watch::Sender<(u64, String)>,
    over: u64,
}

/// The words of a phrase that is over, on their way.
pub struct Coming(oneshot::Receiver<anyhow::Result<Heard>>);

impl Coming {
    /// The words, settled. An error: the phrase is to be recognized whole.
    pub async fn settled(self, within: Duration) -> anyhow::Result<Heard> {
        match tokio::time::timeout(within, self.0).await {
            Ok(Ok(heard)) => heard,
            Ok(Err(_)) => anyhow::bail!("the line is gone"),
            Err(_) => anyhow::bail!("the line is late: no words in {} ms", within.as_millis()),
        }
    }
}

impl Line {
    /// A line and its recognizer's end.
    pub fn open() -> (Line, Hearing) {
        let (orders, taken) = mpsc::unbounded_channel();
        let (words, said) = watch::channel((0, String::new()));
        let line = Line { orders, said, over: 0, gone: 0, open: String::new(), waiting: VecDeque::new(), voice: None };
        (line, Hearing { orders: taken, words, over: 0 })
    }

    /// A phrase goes from its first voice on, by this model, and one with none in it goes nowhere.
    pub fn once_voiced(self, vad: Arc<dyn VadEngine>) -> Line {
        Line { voice: Some(Voice::new(vad)), ..self }
    }

    /// The open phrase as it stands: what is new in it goes.
    pub fn grows(&mut self, phrase: &[i16]) {
        if self.gone == 0 {
            match self.voice.as_mut().map(|voice| voice.begins(phrase)) {
                Some(Some(from)) => self.gone = from,
                Some(None) => return,
                None => {}
            }
        }
        if let Some(new) = phrase.get(self.gone..).filter(|new| !new.is_empty()) {
            let _ = self.orders.send(Order::Sound(new.to_vec()));
            self.gone = phrase.len();
        }
    }

    /// The phrase is over, and this is all of it: what had not gone yet goes too. None: nothing of it went, so nothing
    /// comes. Either way it is waited for until it is [`Line::known`].
    pub fn ends(&mut self, phrase: &[i16]) -> Option<Coming> {
        self.grows(phrase);
        self.waiting.push_back(std::mem::take(&mut self.open));
        self.voice = self.voice.take().map(|voice| Voice::new(voice.vad));
        if std::mem::take(&mut self.gone) == 0 {
            return None;
        }
        self.over += 1;
        let (settled, coming) = oneshot::channel();
        let _ = self.orders.send(Order::End(settled));
        Some(Coming(coming))
    }

    /// The earliest phrase waited for is known, whichever way it went: its words are the caller's from here.
    pub fn known(&mut self) {
        self.waiting.pop_front();
    }

    /// The words that are not known yet, as they stand now.
    pub fn words(&self) -> String {
        let all = self.waiting.iter().chain([&self.open]).map(|words| words.trim());
        all.filter(|words| !words.is_empty()).collect::<Vec<_>>().join(" ")
    }

    /// Comes back when the words of the open phrase have changed. From a line that is gone, never.
    pub async fn changed(&mut self) {
        loop {
            if self.said.changed().await.is_err() {
                return std::future::pending().await;
            }
            // Late words of the phrase before are not this one's.
            let (phrase, words) = self.said.borrow_and_update().clone();
            if phrase == self.over && words != self.open {
                self.open = words;
                return;
            }
        }
    }
}

/// [`Line::changed`] where there may be no line: never, without one.
pub async fn changed(line: &mut Option<Line>) {
    match line {
        Some(line) => line.changed().await,
        None => std::future::pending().await,
    }
}

impl Hearing {
    /// The next order. None: the ear is closed.
    pub async fn next(&mut self) -> Option<Order> {
        let order = self.orders.recv().await?;
        self.over += u64::from(matches!(order, Order::End(_)));
        Some(order)
    }

    /// The words of the open phrase so far, in place of the ones before.
    pub fn say(&self, words: String) {
        self.words.send_replace((self.over, words));
    }

    /// Comes back when the ear is closed.
    pub fn closed(&self) -> impl std::future::Future<Output = ()> + Send + 'static {
        let words = self.words.clone();
        async move { words.closed().await }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vad::energy_vad::EnergyVadEngine;

    async fn sound(hearing: &mut Hearing) -> Vec<i16> {
        match hearing.next().await {
            Some(Order::Sound(pcm)) => pcm,
            Some(Order::End(_)) => panic!("an end, not a sound"),
            None => panic!("the ear is closed"),
        }
    }

    async fn end(hearing: &mut Hearing) -> oneshot::Sender<anyhow::Result<Heard>> {
        match hearing.next().await {
            Some(Order::End(settled)) => settled,
            _ => panic!("no end"),
        }
    }

    fn said(text: &str) -> anyhow::Result<Heard> {
        Ok(Heard { text: text.into(), ..Heard::default() })
    }

    const SOON: Duration = Duration::from_millis(50);

    #[tokio::test(start_paused = true)]
    async fn only_what_is_new_goes() {
        let (mut line, mut hearing) = Line::open();
        let mut phrase = vec![1; 320];
        line.grows(&phrase);
        assert_eq!(sound(&mut hearing).await, [1; 320]);
        line.grows(&phrase);
        phrase.extend([2; 320]);
        line.grows(&phrase);
        assert_eq!(sound(&mut hearing).await, [2; 320], "nothing new sends nothing");
        // Cut with a frame the line has not got yet.
        phrase.extend([3; 160]);
        let coming = line.ends(&phrase).unwrap();
        assert_eq!(sound(&mut hearing).await, [3; 160]);
        end(&mut hearing).await.send(said("да")).unwrap();
        assert_eq!(coming.settled(SOON).await.unwrap().text, "да");
        // The next phrase begins anew.
        line.grows(&[4; 320]);
        assert_eq!(sound(&mut hearing).await, [4; 320]);
    }

    #[tokio::test(start_paused = true)]
    async fn a_line_that_is_late_or_gone_says_so() {
        let (mut line, mut hearing) = Line::open();
        let late = line.ends(&[1; 320]).unwrap();
        sound(&mut hearing).await;
        let held = end(&mut hearing).await;
        assert_eq!(late.settled(SOON).await.unwrap_err().to_string(), "the line is late: no words in 50 ms");
        drop(held);
        let refused = line.ends(&[1; 320]).unwrap();
        sound(&mut hearing).await;
        end(&mut hearing).await.send(Err(anyhow::anyhow!("no money"))).unwrap();
        assert_eq!(refused.settled(SOON).await.unwrap_err().to_string(), "no money");
        let gone = line.ends(&[1; 320]).unwrap();
        drop(hearing);
        assert_eq!(gone.settled(SOON).await.unwrap_err().to_string(), "the line is gone");
        assert!(tokio::time::timeout(SOON, line.changed()).await.is_err(), "no words, and no end of asking for them");
    }

    #[tokio::test(start_paused = true)]
    async fn the_words_of_a_phrase_stay_until_it_is_known() {
        let (mut line, mut hearing) = Line::open();
        hearing.say("включи".into());
        hearing.say("включи свет ".into());
        line.changed().await;
        assert_eq!(line.words(), "включи свет", "the last of them");
        hearing.say("включи свет ".into());
        assert!(tokio::time::timeout(SOON, line.changed()).await.is_err(), "the same words are no news");
        // The phrase is over here, and the recognizer has not been told yet: its late words are not the next one's.
        let _coming = line.ends(&[1; 320]);
        hearing.say("включи свет на".into());
        assert!(tokio::time::timeout(SOON, line.changed()).await.is_err());
        assert_eq!(line.words(), "включи свет");
        sound(&mut hearing).await;
        end(&mut hearing).await;
        hearing.say("и".into());
        line.changed().await;
        assert_eq!(line.words(), "включи свет и");
        // One that went nowhere has its place too.
        line.ends(&[1; 320]);
        assert!(line.ends(&[]).is_none());
        assert_eq!(line.words(), "включи свет и");
        line.known();
        assert_eq!(line.words(), "и");
        line.known();
        assert_eq!(line.words(), "");
        assert!(tokio::time::timeout(SOON, changed(&mut None)).await.is_err(), "no line, no words");
    }

    #[tokio::test(start_paused = true)]
    async fn a_phrase_goes_from_its_first_voice_on_and_a_click_goes_nowhere() {
        const MS: usize = SAMPLE_RATE as usize / 1000;
        let (line, mut hearing) = Line::open();
        let mut line = line.once_voiced(Arc::new(EnergyVadEngine::new(-45.0)));
        let voice = |ms: usize| [8_000, -8_000].repeat(ms * MS / 2);
        let quiet = |ms: usize| vec![0; ms * MS];

        let click = [quiet(500), voice(40), quiet(400)].concat();
        line.grows(&click[..600 * MS]);
        line.grows(&click);
        assert!(line.ends(&click).is_none());
        assert!(tokio::time::timeout(SOON, hearing.next()).await.is_err());

        let phrase = [quiet(1_000), voice(800)].concat();
        for ms in (100..=1_800).step_by(100) {
            line.grows(&phrase[..ms * MS]);
        }
        let coming = line.ends(&phrase);
        assert!(coming.is_some());
        let mut went = Vec::new();
        while let Some(Order::Sound(sound)) = hearing.next().await {
            went.extend(sound);
        }
        assert!(phrase.ends_with(&went), "all of it from there on, once");
        let before = went.len() - 800 * MS;
        assert!((LEAD_IN - 512..=LEAD_IN + 512).contains(&before), "a short lead-in: {before}");
        // The next phrase is looked at anew.
        line.grows(&quiet(900));
        assert!(tokio::time::timeout(SOON, hearing.next()).await.is_err());
    }

    #[tokio::test(start_paused = true)]
    async fn a_closed_ear_ends_the_line() {
        let (line, mut hearing) = Line::open();
        let closed = hearing.closed();
        drop(line);
        closed.await;
        assert!(hearing.next().await.is_none());
    }
}
