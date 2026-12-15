//! The Mac as «Управление экраном» needs it (docs/plans/touch.md, «Компьютер»): Dexter-1 runs through MLX, so Apple
//! silicon only, and it holds about 4,2 GB of memory while it works. macOS's own `sysctl` tells the chip and the
//! memory.

use std::time::Duration;

use serde::Serialize;

const GIB: u64 = 1024 * 1024 * 1024;
/// Less memory than this: «Мало ОЗУ».
pub const MEMORY_MIN: u64 = 8 * GIB;
/// Less than this: «ОЗУ впритык», on only with «Включить всё равно».
pub const MEMORY_EASY: u64 = 16 * GIB;
const ASK_FOR: Duration = Duration::from_secs(3);

/// Whether the Mac takes «Управление экраном».
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Fit {
    Fits,
    /// 8 to 16 GB: it runs, other programs feel it.
    Tight,
    LowMemory,
    /// Not a Mac with Apple silicon.
    NotHere,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Machine {
    /// «Apple M4 Max».
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chip: Option<String>,
    /// Whole gigabytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory_gb: Option<u64>,
    pub fit: Fit,
}

impl Machine {
    /// Why «Управление экраном» cannot run here, in the words of `lang`; None — it can (a tight Mac only when the
    /// person said so).
    pub fn why_not(&self, tight_ok: bool, lang: &str) -> Option<String> {
        let words = crate::talk::pack::of(lang).screen;
        match self.fit {
            Fit::Fits => None,
            Fit::Tight if tight_ok => None,
            Fit::Tight => Some(crate::talk::pack::fill(
                words.memory_tight,
                &[("memory", &self.memory_gb.unwrap_or_default().to_string())],
            )),
            Fit::LowMemory => Some(words.memory_low.to_string()),
            Fit::NotHere => Some(words.not_apple_silicon.to_string()),
        }
    }
}

/// The verdict from what macOS says.
pub fn fit(mac: bool, arm64: bool, memory: Option<u64>) -> Fit {
    if !mac || !arm64 {
        return Fit::NotHere;
    }
    match memory {
        Some(memory) if memory < MEMORY_MIN => Fit::LowMemory,
        Some(memory) if memory < MEMORY_EASY => Fit::Tight,
        _ => Fit::Fits,
    }
}

/// This Mac now.
pub async fn read() -> Machine {
    if !cfg!(target_os = "macos") {
        return Machine { chip: None, memory_gb: None, fit: Fit::NotHere };
    }
    let (chip, memory, arm64) =
        tokio::join!(sysctl("machdep.cpu.brand_string"), sysctl("hw.memsize"), sysctl("hw.optional.arm64"));
    let memory = memory.and_then(|text| text.parse::<u64>().ok());
    let arm64 = arm64.as_deref() == Some("1");
    Machine {
        chip: chip.filter(|chip| !chip.is_empty()),
        memory_gb: memory.map(|bytes| bytes.div_ceil(GIB)),
        fit: fit(true, arm64, memory),
    }
}

async fn sysctl(name: &str) -> Option<String> {
    let output =
        tokio::time::timeout(ASK_FOR, tokio::process::Command::new("/usr/sbin/sysctl").args(["-n", name]).output())
            .await
            .ok()?
            .ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apple_silicon_with_memory_to_spare_fits() {
        assert_eq!(fit(true, true, Some(36 * GIB)), Fit::Fits);
        assert_eq!(fit(true, true, Some(16 * GIB)), Fit::Fits);
        assert_eq!(fit(true, true, Some(8 * GIB)), Fit::Tight);
        assert_eq!(fit(true, true, Some(4 * GIB)), Fit::LowMemory);
        assert_eq!(fit(true, false, Some(64 * GIB)), Fit::NotHere);
        assert_eq!(fit(false, true, Some(64 * GIB)), Fit::NotHere);
    }

    #[test]
    fn a_tight_mac_runs_only_when_the_person_said_so() {
        let tight = Machine { chip: None, memory_gb: Some(8), fit: Fit::Tight };
        let said = crate::talk::pack::of("ru").screen.memory_tight.replace("{memory}", "8");
        assert_eq!(tight.why_not(false, "ru"), Some(said));
        assert!(tight.why_not(true, "ru").is_none());
        let low = Machine { chip: None, memory_gb: Some(4), fit: Fit::LowMemory };
        assert_eq!(low.why_not(true, "en").as_deref(), Some(crate::talk::pack::of("en").screen.memory_low));
    }
}
