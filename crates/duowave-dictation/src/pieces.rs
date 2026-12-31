//! Dictation's sound cut into pieces on pauses, so each piece is recognized while the person is still talking and only
//! the last one is left at the end (docs/plans/dictation.md, Д1). A piece is cut at a pause of [`Cutting::pause`]
//! after speech, or by force at [`Cutting::longest`]. Silence is never a piece: sound before any speech keeps only a
//! short lead-in ([`Cutting::lead_in`]), and a piece with less speech than [`Cutting::least_speech`] (a click, a
//! breath) is dropped.

use std::time::Duration;

use duowave_hearing::vad::vad_engine::{VadEngine, VadStream};
use duowave_hearing::SAMPLE_RATE;

/// Where the sound is cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cutting {
    /// A pause this long after speech ends a piece (talk uses 0.4 s; for dictation a cut mid-sentence is worse).
    pub pause: Duration,
    /// A piece is cut by force at this length.
    pub longest: Duration,
    /// The sound kept before the first speech of a piece.
    pub lead_in: Duration,
    /// Less speech than this in a piece is no speech.
    pub least_speech: Duration,
    /// The voice activity probability that counts as speech.
    pub threshold: f64,
}

impl Default for Cutting {
    fn default() -> Cutting {
        Cutting {
            pause: Duration::from_millis(600),
            longest: Duration::from_secs(14),
            lead_in: Duration::from_millis(300),
            least_speech: Duration::from_millis(90),
            threshold: 0.5,
        }
    }
}

/// A piece of the dictation's sound: 16 kHz mono.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub pcm: Vec<i16>,
    /// Its first sample's place in the dictation, in samples.
    pub start: u64,
    /// Cut by force, not on a pause: the sentence may go on in the next piece.
    pub forced: bool,
}

/// Cuts a dictation's sound as it comes.
pub struct Cutter {
    cutting: Cutting,
    vad: Box<dyn VadStream>,
    window: usize,
    /// Samples not yet in a whole VAD window.
    pending: Vec<i16>,
    piece: Vec<i16>,
    piece_start: u64,
    speech: usize,
    /// The most speech a piece held and the likeliest window, for what is said of a sound with no voice in it.
    most_speech: usize,
    likeliest: f64,
    /// The samples of the piece's last run without speech.
    quiet: usize,
    /// Samples taken so far.
    taken: u64,
    /// Whether any piece held speech.
    any_speech: bool,
}

fn samples(duration: Duration) -> usize {
    (duration.as_secs_f64() * f64::from(SAMPLE_RATE)).round() as usize
}

impl Cutter {
    pub fn new(vad: &dyn VadEngine, cutting: Cutting) -> Cutter {
        Cutter {
            cutting,
            vad: vad.create_stream(),
            window: vad.window_samples().max(1),
            pending: Vec::new(),
            piece: Vec::new(),
            piece_start: 0,
            speech: 0,
            most_speech: 0,
            likeliest: 0.0,
            quiet: 0,
            taken: 0,
            any_speech: false,
        }
    }

    /// Takes sound; the pieces it completed.
    pub fn push(&mut self, pcm: &[i16]) -> Vec<Piece> {
        let mut cut = Vec::new();
        self.pending.extend_from_slice(pcm);
        let whole = self.pending.len() / self.window * self.window;
        let pending = std::mem::take(&mut self.pending);
        for window in pending[..whole].chunks(self.window) {
            if let Some(piece) = self.window_in(window) {
                cut.push(piece);
            }
        }
        self.pending = pending[whole..].to_vec();
        cut
    }

    fn window_in(&mut self, window: &[i16]) -> Option<Piece> {
        let floats: Vec<f32> = window.iter().map(|&sample| f32::from(sample) / 32768.0).collect();
        let speech = match self.vad.probability(&floats) {
            Ok(probability) => {
                self.likeliest = self.likeliest.max(probability);
                probability >= self.cutting.threshold
            }
            Err(error) => {
                tracing::warn!(target: "dictation", "voice activity: {error:#}");
                false
            }
        };
        self.piece.extend_from_slice(window);
        self.taken += window.len() as u64;
        if self.speech == 0 && !speech {
            // No speech yet in this piece: keep only the lead-in.
            let keep = samples(self.cutting.lead_in);
            if self.piece.len() > keep {
                let drop = self.piece.len() - keep;
                self.piece.drain(..drop);
            }
            self.piece_start = self.taken - self.piece.len() as u64;
            return None;
        }
        if speech {
            self.speech += window.len();
            self.most_speech = self.most_speech.max(self.speech);
            self.quiet = 0;
        } else {
            self.quiet += window.len();
        }
        if self.quiet >= samples(self.cutting.pause) {
            return self.cut(false);
        }
        if self.piece.len() >= samples(self.cutting.longest) {
            return self.cut(true);
        }
        None
    }

    /// The piece not cut yet, from its lead-in on, once there is a voice in it. It only grows until it is cut.
    pub fn open(&self) -> Option<&[i16]> {
        self.voiced().then_some(self.piece.as_slice())
    }

    fn voiced(&self) -> bool {
        self.speech >= samples(self.cutting.least_speech)
    }

    fn cut(&mut self, forced: bool) -> Option<Piece> {
        let pcm = std::mem::take(&mut self.piece);
        let start = self.piece_start;
        let enough = self.voiced();
        self.piece_start = self.taken;
        self.speech = 0;
        self.quiet = 0;
        if !enough {
            return None;
        }
        self.any_speech = true;
        Some(Piece { pcm, start, forced })
    }

    /// The rest as the last piece, when it holds speech.
    pub fn finish(&mut self) -> Option<Piece> {
        let pending = std::mem::take(&mut self.pending);
        if self.speech == 0 {
            return None;
        }
        self.piece.extend_from_slice(&pending);
        self.taken += pending.len() as u64;
        self.cut(false)
    }

    /// Whether any piece held speech so far.
    pub fn heard_speech(&self) -> bool {
        self.any_speech
    }

    /// The sound taken so far.
    pub fn taken(&self) -> Duration {
        Duration::from_secs_f64(self.taken as f64 / f64::from(SAMPLE_RATE))
    }
}

/// A piece of sound cut elsewhere (the talk's ear cuts by level), from a short lead-in before its first speech on. None:
/// no speech in it — a click, a breath, a tone. A recognition model given such a sound makes words up.
pub fn voiced(vad: &dyn VadEngine, pcm: &[i16]) -> Option<Vec<i16>> {
    voiced_or_why(vad, pcm).ok()
}

/// Why a sound was taken for no voice: numbers for the log, so a word dropped by mistake can be told from a click.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoVoice {
    /// The speech found in it, less than [`Cutting::least_speech`].
    pub speech: Duration,
    /// The likeliest window's probability of speech.
    pub likeliest: f64,
    /// Its loudest sample, in dB of full scale.
    pub peak_db: f64,
}

/// As [`voiced`], with the reason where there is no voice.
pub fn voiced_or_why(vad: &dyn VadEngine, pcm: &[i16]) -> Result<Vec<i16>, NoVoice> {
    let whole = Cutting { pause: Duration::MAX, longest: Duration::MAX, ..Cutting::default() };
    let mut cutter = Cutter::new(vad, whole);
    cutter.push(pcm);
    cutter.finish().map(|piece| piece.pcm).ok_or_else(|| NoVoice {
        speech: Duration::from_secs_f64(cutter.most_speech as f64 / f64::from(SAMPLE_RATE)),
        likeliest: cutter.likeliest,
        peak_db: 20.0 * (f64::from(pcm.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0).max(1)) / 32768.0).log10(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use duowave_hearing::vad::energy_vad::EnergyVadEngine;

    /// Synthetic sound: a 300 Hz tone for speech (loud enough for the energy VAD) and zeros for silence.
    pub(crate) fn tone(millis: u64) -> Vec<i16> {
        let n = samples(Duration::from_millis(millis));
        (0..n).map(|i| ((i as f64 * 300.0 * std::f64::consts::TAU / 16000.0).sin() * 8000.0) as i16).collect()
    }

    pub(crate) fn silence(millis: u64) -> Vec<i16> {
        vec![0; samples(Duration::from_millis(millis))]
    }

    pub(crate) fn energy() -> EnergyVadEngine {
        EnergyVadEngine::new(-45.0)
    }

    #[test]
    fn a_piece_cut_elsewhere_begins_with_its_voice_and_one_without_is_none() {
        let lead = samples(Cutting::default().lead_in);
        let piece = voiced(&energy(), &[silence(1500), tone(800), silence(400)].concat()).expect("a voice");
        let kept = piece.len() - samples(Duration::from_millis(1200));
        assert!(kept <= lead + 1024 && kept + 1024 >= lead, "a short lead-in before it: {kept}");
        assert_eq!(voiced(&energy(), &silence(900)), None);
        assert_eq!(voiced(&energy(), &[silence(500), tone(40), silence(400)].concat()), None, "a click");
        let why = voiced_or_why(&energy(), &[silence(500), tone(40), silence(400)].concat()).expect_err("a click");
        assert!(why.speech > Duration::ZERO && why.speech < Cutting::default().least_speech, "{why:?}");
        assert!((-13.0..-11.0).contains(&why.peak_db), "{why:?}");
    }

    /// Finding 52 of docs/plans/continuous-talk-b9-fixes.md: GigaAM v4 reads our «слушаю» tone as «Да.», a click and a
    /// breath as «Okay.». Silero hears no voice in any of them.
    #[cfg(feature = "silero")]
    #[test]
    fn silero_hears_no_voice_in_our_tone_a_click_or_a_breath() {
        let silero = silero();
        let wav = include_bytes!("../sounds/marimba_start.wav");
        let data = wav.windows(4).position(|at| at == b"data").expect("its data") + 8;
        let channels = usize::from(u16::from_le_bytes([wav[22], wav[23]]));
        let rate = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]) as f64;
        let sound: Vec<i16> =
            wav[data..].chunks_exact(2 * channels).map(|frame| i16::from_le_bytes([frame[0], frame[1]])).collect();
        let at = |i: usize| sound.get((i as f64 * rate / 16_000.0) as usize).copied().unwrap_or(0);
        // A hiss, the same each time (a linear congruential generator).
        let mut seed = 1u32;
        let mut hiss = |loud: f64| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (f64::from(seed as i32) / f64::from(i32::MAX) * loud * 32_767.0) as i16
        };
        let room = 0.0015;
        for quieter in [1, 3, 10] {
            let tone: Vec<i16> = (0..19_200).map(|i| (at(i) / quieter).saturating_add(hiss(room))).collect();
            assert_eq!(voiced(&silero, &tone).map(|voice| voice.len()), None, "our tone / {quieter}");
        }
        let click: Vec<i16> = (0..19_200)
            .map(|i| {
                hiss(if (11_200..12_800).contains(&i) { 0.2 * (-f64::from(i - 11_200) / 200.0).exp() } else { room })
            })
            .collect();
        assert_eq!(voiced(&silero, &click).map(|voice| voice.len()), None, "a click");
        let breath: Vec<i16> = (0..19_200)
            .map(|i| match i {
                8_000..14_400 => hiss(0.03 * (std::f64::consts::PI * f64::from(i - 8_000) / 6_400.0).sin()),
                _ => hiss(room),
            })
            .collect();
        assert_eq!(voiced(&silero, &breath).map(|voice| voice.len()), None, "a breath");
    }

    #[cfg(feature = "silero")]
    fn silero() -> duowave_hearing::vad::silero_vad::SileroVadEngine {
        let model = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/silero_vad.onnx");
        duowave_hearing::vad::silero_vad::SileroVadEngine::load(&model).expect("the model in assets/ loads")
    }

    /// A hand check on real speech: how much of each WAV file named in VOICED_WAVS (paths split by `:`) is kept.
    ///
    /// VOICED_WAVS=a.wav:b.wav cargo test -p duowave-dictation --features silero --lib voiced -- --ignored --nocapture
    #[cfg(feature = "silero")]
    #[test]
    #[ignore = "a hand check: VOICED_WAVS names 16 kHz mono 16-bit WAV files"]
    fn voiced_of_the_wav_files_named() {
        let silero = silero();
        let paths = std::env::var("VOICED_WAVS").expect("VOICED_WAVS names the files");
        for path in paths.split(':').filter(|path| !path.is_empty()) {
            let wav = std::fs::read(path).expect("the file");
            let data = wav.windows(4).position(|at| at == b"data").expect("its data") + 8;
            let pcm: Vec<i16> = wav[data..].chunks_exact(2).map(|at| i16::from_le_bytes([at[0], at[1]])).collect();
            for quieter in [1, 4, 16, 40] {
                let pcm: Vec<i16> = pcm.iter().map(|sample| sample / quieter).collect();
                let kept = voiced(&silero, &pcm).map(|voice| voice.len() / 16);
                println!("{path} / {quieter}: {} ms, kept {kept:?}", pcm.len() / 16);
            }
        }
    }

    fn cut_all(cutter: &mut Cutter, parts: &[Vec<i16>]) -> Vec<Piece> {
        let mut pieces = Vec::new();
        for part in parts {
            // Fed in uneven chunks, as a microphone gives them.
            for chunk in part.chunks(700) {
                pieces.extend(cutter.push(chunk));
            }
        }
        pieces
    }

    fn secs(piece: &Piece) -> f64 {
        piece.pcm.len() as f64 / 16000.0
    }

    #[test]
    fn a_pause_of_0_6_s_after_speech_cuts_a_piece_and_shorter_pauses_do_not() {
        let mut cutter = Cutter::new(&energy(), Cutting::default());
        let pieces = cut_all(&mut cutter, &[tone(1000), silence(400), tone(800), silence(700), tone(500)]);
        assert_eq!(pieces.len(), 1, "the 0.4 s pause stays inside the first piece");
        assert!(!pieces[0].forced);
        assert!((2.7..3.0).contains(&secs(&pieces[0])), "{}", secs(&pieces[0]));
        let last = cutter.finish().unwrap();
        assert!((0.4..0.7).contains(&secs(&last)), "{}", secs(&last));
        assert!(last.start > pieces[0].start);
    }

    #[test]
    fn a_long_stretch_without_a_pause_is_cut_by_force_at_14_s() {
        let mut cutter = Cutter::new(&energy(), Cutting::default());
        let pieces = cut_all(&mut cutter, &[tone(20_000)]);
        assert_eq!(pieces.len(), 1);
        assert!(pieces[0].forced);
        assert!((13.9..14.1).contains(&secs(&pieces[0])));
        let rest = cutter.finish().unwrap();
        assert!(!rest.forced);
        assert!((5.9..6.1).contains(&secs(&rest)));
    }

    #[test]
    fn silence_is_never_a_piece_and_only_a_short_lead_in_is_kept() {
        let mut cutter = Cutter::new(&energy(), Cutting::default());
        assert!(cut_all(&mut cutter, &[silence(5000)]).is_empty());
        assert!(cutter.finish().is_none());
        assert!(!cutter.heard_speech());

        let mut cutter = Cutter::new(&energy(), Cutting::default());
        let pieces = cut_all(&mut cutter, &[silence(5000), tone(1000), silence(700)]);
        assert_eq!(pieces.len(), 1);
        assert!(secs(&pieces[0]) < 2.1, "5 s of silence before the speech are not in the piece");
        assert!(pieces[0].start >= 4 * 16000);
        assert!(cutter.heard_speech());
    }

    #[test]
    fn a_click_is_not_speech() {
        let mut cutter = Cutter::new(&energy(), Cutting::default());
        let pieces = cut_all(&mut cutter, &[silence(500), tone(40), silence(1000), tone(30)]);
        assert!(pieces.is_empty());
        assert!(cutter.finish().is_none());
        assert!(!cutter.heard_speech());
    }
}
