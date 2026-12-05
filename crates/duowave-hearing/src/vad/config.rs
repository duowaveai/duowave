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
}
