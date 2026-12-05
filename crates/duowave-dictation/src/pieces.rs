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
            Ok(probability) => probability >= self.cutting.threshold,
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

    fn cut(&mut self, forced: bool) -> Option<Piece> {
        let pcm = std::mem::take(&mut self.piece);
        let start = self.piece_start;
        let enough = self.speech >= samples(self.cutting.least_speech);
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
