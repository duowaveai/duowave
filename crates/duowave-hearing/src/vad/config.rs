//! Which voice activity detection runs, as the program sets it (DuoWave reads it from its `.env`).

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadEngine {
    Silero,
    Energy,
}

#[derive(Debug, Clone)]
pub struct VadConfig {
    pub engine: VadEngine,
    pub model_path: PathBuf,
    pub energy_threshold_dbfs: f64,
    /// Smart Turn's model (`turn`): the end of a turn read from the sound, in shadow. Not there — not run.
    pub turn_model_path: PathBuf,
}
