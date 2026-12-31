//! The channel's voice (docs/plans/audio-interface-3.md, «К2»): the answer's phrases as they come, each in the
//! computer's voice (`VoiceService::for_computer`, its ready phrases first), one synthesized ahead, played in order
//! through the port. It remembers which were said to their end: the history keeps only those (К7).
//!
//! Its own task: the channel sends what to say and what to do; the mouth tells what became of each phrase.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use futures::FutureExt;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::Speak;
use crate::ear::port::AudioPort;

/// How many phrases are synthesized ahead of the one playing.
const AHEAD: usize = 1;
/// A phrase the voice has not made in this time is asked for once more, then not said.
const SYNTHESIS_LIMIT: Duration = Duration::from_secs(30);

/// What the channel asks of the mouth.
pub enum Ask {
    /// A phrase to say after the ones before it.
    Say {
        id: u64,
        text: String,
    },
    /// The same in a voice of its own: private words, which not every voice may say (`Speak::for_private`).
    SayBy {
        id: u64,
        text: String,
        voice: Arc<dyn Speak>,
    },
    /// A sound over what is said, or after a `Stop` asked before it: played straight into the port, it would be
    /// stopped by that one.
    Sound(tones::Sound),
    /// Silence now: what plays stops, what waits is dropped.
    Stop,
    Pause,
    Resume,
}

/// What became of a phrase.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// It began to sound.
    Started { id: u64 },
    /// It ended: `full` — said to its end.
    Ended { id: u64, full: bool },
    /// The voice made no sound of it, asked twice: it is not said.
    Unsaid { id: u64 },
    /// Nothing waits and nothing plays.
    Idle,
}

/// The mouth's handle.
#[derive(Clone)]
pub struct Mouth {
    asks: mpsc::UnboundedSender<Ask>,
}

impl Mouth {
    /// The mouth starts; what it tells comes to `told`.
    pub fn start(port: Arc<dyn AudioPort>, voice: Arc<dyn Speak>, told: mpsc::UnboundedSender<Told>) -> Mouth {
        let (asks, receiver) = mpsc::unbounded_channel();
        tokio::spawn(run(port, voice, receiver, told));
        Mouth { asks }
    }

    pub fn ask(&self, ask: Ask) {
        let _ = self.asks.send(ask);
    }
}

type Synthesis = (u64, Option<(Vec<i16>, u32)>);

/// A phrase in the voice; None — it made none in its time.
async fn make(voice: &Arc<dyn Speak>, text: &str, cancel: &CancellationToken) -> Option<(Vec<i16>, u32)> {
    match tokio::time::timeout(SYNTHESIS_LIMIT, voice.synthesize(text, cancel)).await {
        Ok(made) => made,
        Err(_) => {
            tracing::warn!(target: "talk", "the computer's voice made no sound in {SYNTHESIS_LIMIT:?}");
            None
        }
    }
}

async fn run(
    port: Arc<dyn AudioPort>,
    voice: Arc<dyn Speak>,
    mut asks: mpsc::UnboundedReceiver<Ask>,
    told: mpsc::UnboundedSender<Told>,
) {
    let mut waiting: VecDeque<(u64, String, Arc<dyn Speak>)> = VecDeque::new();
    let mut ready: HashMap<u64, Option<(Vec<i16>, u32)>> = HashMap::new();
    let mut making: Vec<u64> = Vec::new();
    let (made_by, mut made) = mpsc::unbounded_channel::<Synthesis>();
    let mut cancel = CancellationToken::new();
    let mut playing: Option<(u64, BoxFuture<'static, bool>)> = None;
    // When the phrase playing must have ended, and since when it is paused (a pause does not count).
    let mut deadline = Instant::now();
    let mut paused: Option<Instant> = None;
    let mut idle = true;
    loop {
        // Synthesize ahead: the next phrases not made yet.
        for (id, text, voice) in waiting.iter().take(AHEAD + 1) {
            if ready.contains_key(id) || making.contains(id) {
                continue;
            }
            making.push(*id);
            let (id, text, voice, made_by, cancel) =
                (*id, text.clone(), voice.clone(), made_by.clone(), cancel.clone());
            tokio::spawn(async move {
                let mut made = make(&voice, &text, &cancel).await;
                // Once more (docs/plans/voiced-results.md, rule 6): the phrase not made is a hole in the answer.
                if made.is_none() && !cancel.is_cancelled() && voice.ready() {
                    tracing::warn!(target: "talk", "a phrase was not voiced: once more");
                    made = make(&voice, &text, &cancel).await;
                }
                let _ = made_by.send((id, made));
            });
        }
        // The next phrase plays once it is made, in order; not while it is paused, between two phrases too.
        if playing.is_none() && paused.is_none() {
            if let Some((id, _, _)) = waiting.front() {
                if let Some(sound) = ready.remove(id) {
                    let id = *id;
                    waiting.pop_front();
                    match sound {
                        Some((samples, rate)) => {
                            let _ = told.send(Told::Started { id });
                            let length = Duration::from_millis(samples.len() as u64 * 1000 / u64::from(rate.max(1)));
                            // Still «playing» this long after its own length, it was not played: the port never
                            // said it ended (27.11, the trial of main: the Mac's engine stopped under a scheduled
                            // buffer, and the channel said «Отвечаю» for good). The port says how long: a phone
                            // fetches the sound first, over a mobile network too (the phone session's note of 18.12).
                            deadline = Instant::now() + length + port.play_grace();
                            playing = Some((id, port.play(samples, rate)));
                        }
                        None => {
                            let _ = told.send(Told::Unsaid { id });
                            continue;
                        }
                    }
                }
            }
        }
        let quiet = playing.is_none() && waiting.is_empty();
        if quiet && !idle {
            idle = true;
            let _ = told.send(Told::Idle);
        }
        tokio::select! {
            ask = asks.recv() => match ask {
                None => return,
                Some(Ask::Say { id, text }) => {
                    idle = false;
                    waiting.push_back((id, text, voice.clone()));
                }
                Some(Ask::SayBy { id, text, voice }) => {
                    idle = false;
                    waiting.push_back((id, text, voice));
                }
                Some(Ask::Sound(tone)) => sound(&port, tone),
                Some(Ask::Stop) => {
                    paused = None;
                    cancel.cancel();
                    cancel = CancellationToken::new();
                    port.stop_playing();
                    if let Some((id, _)) = playing.take() {
                        let _ = told.send(Told::Ended { id, full: false });
                    }
                    for (id, _, _) in waiting.drain(..) {
                        let _ = told.send(Told::Ended { id, full: false });
                    }
                    ready.clear();
                    making.clear();
                }
                Some(Ask::Pause) => {
                    paused.get_or_insert_with(Instant::now);
                    port.pause();
                }
                Some(Ask::Resume) => {
                    if let Some(since) = paused.take() {
                        deadline += since.elapsed();
                    }
                    port.resume();
                }
            },
            Some((id, sound)) = made.recv() => {
                making.retain(|making| *making != id);
                if waiting.iter().any(|(waits, _, _)| *waits == id) {
                    ready.insert(id, sound);
                }
            }
            full = async {
                match playing.as_mut() {
                    Some((_, play)) => play.await,
                    None => std::future::pending().await,
                }
            } => {
                if let Some((id, _)) = playing.take() {
                    let _ = told.send(Told::Ended { id, full });
                }
            }
            _ = tokio::time::sleep_until(deadline), if playing.is_some() && paused.is_none() => {
                tracing::warn!(target: "talk", "the computer's voice did not say a phrase ended: it is taken as cut");
                port.stop_playing();
                if let Some((id, _)) = playing.take() {
                    let _ = told.send(Told::Ended { id, full: false });
                }
            }
        }
    }
}

/// The talk's sounds (the panel's voice/tones.ts plays the same files). The walkie-talkie's are Handy's marimba as made,
/// the owner's pick of 06.12 after a chime they did not like — «слушаю» its start (B4), «услышала» its stop (B3). The
/// dictation has the same marimba a fourth higher and shorter, so the two are told apart (duowave-dictation, `sounds`).
/// A call («Разговор») has its own (docs/plans/call-sounds.md; owner, 26.12): a start, an end, and two soft marks — the
/// person has finished, the person may speak.
pub mod tones {
    use duowave_dictation::sounds::{call, marimba, CallTone, Tone};

    /// How long after «слушаю» the ear takes no sound for speech: the marimba's strike and the loud part of its ring.
    /// Its quiet tail (under −20 dB by then) is the room's noise to the ear. Not the whole 0.58 s: the ear learns the
    /// room's noise right after this, and the voice of a person who speaks at once would be taken for it.
    pub const QUIET_MS: u64 = 300;

    /// A sound for the port: 16-bit samples and their rate.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct Sound {
        pub samples: Vec<i16>,
        pub rate: u32,
    }

    impl Sound {
        /// How long it plays, in ms.
        pub fn ms(&self) -> u64 {
            if self.rate == 0 {
                return 0;
            }
            self.samples.len() as u64 * 1000 / u64::from(self.rate)
        }
    }

    fn at(tone: Tone, volume: u8) -> Sound {
        let clip = marimba(tone).at(f32::from(volume.min(100)) / 100.0);
        Sound { samples: clip.pcm(), rate: clip.rate }
    }

    /// «Слушаю»: the microphone opens. `volume` in percent of the marimba as made.
    pub fn listen(volume: u8) -> Sound {
        at(Tone::Start, volume)
    }

    /// «Услышала»: the thought went on its way.
    pub fn heard(volume: u8) -> Sound {
        at(Tone::Stop, volume)
    }

    fn of_call(tone: CallTone, volume: u8) -> Sound {
        let clip = call(tone).at(f32::from(volume.min(100)) / 100.0);
        Sound { samples: clip.pcm(), rate: clip.rate }
    }

    /// A call began.
    pub fn call_start(volume: u8) -> Sound {
        of_call(CallTone::Start, volume)
    }

    /// A call ended.
    pub fn call_end(volume: u8) -> Sound {
        of_call(CallTone::End, volume)
    }

    /// A call's mark: the person has finished, the phrase goes to be answered.
    pub fn mark_heard(volume: u8) -> Sound {
        of_call(CallTone::Heard, volume)
    }

    /// A call's mark: the person may speak.
    pub fn mark_yours(volume: u8) -> Sound {
        of_call(CallTone::Yours, volume)
    }

    /// A line shown and not said (docs/plans/continuous-talk.md, А5): «услышала», half as loud.
    pub fn shown(volume: u8) -> Sound {
        at(Tone::Stop, volume / 2)
    }

    /// «Не мне»: the open window heard a phrase that was not said to the home (talk/window.rs) — a short sound, not
    /// silence, so the person knows it was heard and let go.
    pub fn let_go(volume: u8) -> Sound {
        at(Tone::Nothing, volume)
    }

    /// How much higher a timer's strikes are than «слушаю»: a fifth.
    const RING_HIGHER: f64 = 1.5;
    /// One strike of a timer's ring, and the pause after it, in ms.
    const RING_STRIKE_MS: u64 = 220;
    const RING_GAP_MS: u64 = 90;
    /// Strikes in one ring.
    const RING_STRIKES: usize = 3;

    /// A timer rings (stage 6 of docs/plans/agent-first-decisions.md): three quick strikes of the marimba a fifth
    /// above «слушаю», apart from every talk sound; the channel plays it again and again until the timer stops.
    pub fn ring(volume: u8) -> Sound {
        let strike =
            marimba(Tone::Start).higher(RING_HIGHER).cut(RING_STRIKE_MS).at(f32::from(volume.min(100)) / 100.0);
        let gap = vec![0.0; (u64::from(strike.rate) * RING_GAP_MS / 1000) as usize];
        let mut samples = Vec::new();
        for _ in 0..RING_STRIKES {
            samples.extend_from_slice(&strike.samples);
            samples.extend_from_slice(&gap);
        }
        let clip = duowave_dictation::sounds::Clip { samples, rate: strike.rate };
        Sound { samples: clip.pcm(), rate: clip.rate }
    }
}

/// A sound played and forgotten: the tones go on while the channel goes on.
pub fn sound(port: &Arc<dyn AudioPort>, sound: tones::Sound) {
    let play = port.tone(sound.samples, sound.rate).map(|_| ());
    tokio::spawn(play);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_talk_sounds_are_the_marimba_at_its_volume() {
        let listen = tones::listen(100);
        // The ear does not take its first `ms` for speech (the microphone hears the marimba).
        assert_eq!(listen.rate, 44_100);
        assert_eq!(listen.ms(), 579);
        assert_eq!(tones::heard(100).ms(), 788);
        let peak = |sound: &tones::Sound| sound.samples.iter().map(|sample| sample.unsigned_abs()).max().unwrap_or(0);
        assert!(peak(&listen) > 10_000, "listen {}", peak(&listen));
        let half = peak(&tones::listen(50));
        assert!(half.abs_diff(peak(&listen) / 2) <= 1, "half {half}");
        // A timer's ring: three short strikes, under a second, at the volume asked.
        let ring = tones::ring(100);
        assert_eq!((ring.rate, ring.ms()), (44_100, 930));
        assert!(peak(&ring) > 5_000 && peak(&tones::ring(0)) == 0, "ring {}", peak(&ring));
        assert_eq!(peak(&tones::listen(0)), 0);
        assert_eq!(tones::listen(250), listen, "no louder than as made");
        // After the ear's quiet stretch the marimba is down to its tail.
        let after = tones::Sound {
            samples: listen.samples[(44_100 * tones::QUIET_MS / 1000) as usize..].to_vec(),
            rate: 44_100,
        };
        assert!(peak(&after) * 10 < peak(&listen), "the tail {} against {}", peak(&after), peak(&listen));
        // So is a call's start: its last drop is over.
        let start = tones::call_start(100);
        let after = tones::Sound {
            samples: start.samples[(u64::from(start.rate) * tones::QUIET_MS / 1000) as usize..].to_vec(),
            rate: start.rate,
        };
        assert!(peak(&after) * 10 < peak(&start), "the tail {} against {}", peak(&after), peak(&start));
    }

    /// Half a second of sound at 16 kHz for every phrase, made at once.
    struct HalfSecond;

    impl Speak for HalfSecond {
        fn ready(&self) -> bool {
            true
        }

        fn synthesize(&self, _text: &str, _cancel: &CancellationToken) -> BoxFuture<'static, Option<(Vec<i16>, u32)>> {
            async { Some((vec![100; 8000], 16_000)) }.boxed()
        }
    }

    async fn next(told: &mut mpsc::UnboundedReceiver<Told>) -> Told {
        tokio::time::timeout(Duration::from_secs(120), told.recv()).await.expect("the mouth told").expect("open")
    }

    /// 27.11, the trial of main: the Mac's engine stopped under a scheduled buffer, its «played» never came, and the
    /// channel said «Отвечаю» for good; the next press only stopped that answer.
    #[tokio::test(start_paused = true)]
    async fn a_phrase_the_port_never_ends_is_taken_as_cut_after_its_length() {
        let port = Arc::new(crate::ear::port::fake::FakePort::default());
        *port.speed.lock().unwrap() = 1000.0;
        let (told_by, mut told) = mpsc::unbounded_channel();
        let mouth = Mouth::start(port.clone(), Arc::new(HalfSecond), told_by);
        let began = Instant::now();
        mouth.ask(Ask::Say {
            id: 1, text: "Курс соланы — семьдесят три доллара.".into()
        });
        assert_eq!(next(&mut told).await, Told::Started { id: 1 });
        assert_eq!(next(&mut told).await, Told::Ended { id: 1, full: false });
        let after = began.elapsed();
        assert!(after >= Duration::from_millis(3500) && after < Duration::from_secs(5), "{after:?}");
        assert_eq!(next(&mut told).await, Told::Idle);
        // The next phrase plays as usual.
        *port.speed.lock().unwrap() = 1.0;
        mouth.ask(Ask::Say { id: 2, text: "Ещё что-нибудь?".into() });
        assert_eq!(next(&mut told).await, Told::Started { id: 2 });
        assert_eq!(next(&mut told).await, Told::Ended { id: 2, full: true });
    }

    /// A voice that makes nothing the first `.0` times it is asked.
    struct Stumbles(usize, std::sync::atomic::AtomicUsize);

    impl Speak for Stumbles {
        fn ready(&self) -> bool {
            true
        }

        fn synthesize(&self, _text: &str, _cancel: &CancellationToken) -> BoxFuture<'static, Option<(Vec<i16>, u32)>> {
            use std::sync::atomic::Ordering;
            let asked = self.1.fetch_add(1, Ordering::SeqCst);
            let made = asked >= self.0;
            async move { made.then(|| (vec![100; 8000], 16_000)) }.boxed()
        }
    }

    /// docs/plans/voiced-results.md, rule 6: a phrase not made is asked for once more; not made again, it is told as
    /// not said, and the next one goes on.
    #[tokio::test(start_paused = true)]
    async fn a_phrase_not_made_is_asked_for_once_more() {
        let say = |stumbles: usize| {
            let (told_by, told) = mpsc::unbounded_channel();
            let port = Arc::new(crate::ear::port::fake::FakePort::default());
            let mouth = Mouth::start(port, Arc::new(Stumbles(stumbles, Default::default())), told_by);
            mouth.ask(Ask::Say { id: 1, text: "Борщ варят полтора часа.".into() });
            (mouth, told)
        };
        let (_mouth, mut told) = say(1);
        assert_eq!(next(&mut told).await, Told::Started { id: 1 });
        assert_eq!(next(&mut told).await, Told::Ended { id: 1, full: true });
        let (mouth, mut told) = say(2);
        assert_eq!(next(&mut told).await, Told::Unsaid { id: 1 }, "not made twice: not said");
        mouth.ask(Ask::Say { id: 2, text: "Что ещё?".into() });
        while next(&mut told).await != (Told::Ended { id: 2, full: true }) {}
    }

    /// Speaking over the computer pauses the phrase: the pause does not count against its time.
    #[tokio::test(start_paused = true)]
    async fn a_paused_phrase_is_not_cut_by_its_time() {
        let port = Arc::new(crate::ear::port::fake::FakePort::default());
        *port.speed.lock().unwrap() = 1000.0;
        let (told_by, mut told) = mpsc::unbounded_channel();
        let mouth = Mouth::start(port.clone(), Arc::new(HalfSecond), told_by);
        mouth.ask(Ask::Say { id: 1, text: "Длинный ответ.".into() });
        assert_eq!(next(&mut told).await, Told::Started { id: 1 });
        mouth.ask(Ask::Pause);
        tokio::time::sleep(Duration::from_secs(20)).await;
        assert!(told.try_recv().is_err(), "nothing ended while paused");
        let resumed = Instant::now();
        mouth.ask(Ask::Resume);
        assert_eq!(next(&mut told).await, Told::Ended { id: 1, full: false });
        assert!(resumed.elapsed() >= Duration::from_secs(3), "{:?}", resumed.elapsed());
    }
}
