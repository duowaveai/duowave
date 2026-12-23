//! What ScreenWave downloads, as descriptions (docs/plans/touch-windows-linux.md, «The installer»): the client that
//! sees the screen and presses on every system, and the models that find the place a press goes to. The installer
//! (install.rs), the keepers of sources and files (source.rs, model.rs), the server's keeper (server.rs) and the page
//! read them here: another model is one more description, and its download, its update, its folder and its removal are
//! there already.
//!
//! Only what is described here ever comes down, every file of it pinned by a hash: nobody types an address of a model.
//! One model works at a time, and which one is the computer's own answer (`machine::Aim`).

use super::machine::Device;

/// Sources at a commit: one archive, its files checked by their tree hash (source.rs).
#[derive(Debug, PartialEq, Eq)]
pub struct Sources {
    pub commit: &'static str,
    /// Where the archive is, `{commit}` in the address.
    pub archive: &'static str,
    pub tree_sha256: &'static str,
}

impl Sources {
    /// The commit as folders are named by it.
    pub fn short(&self) -> &'static str {
        &self.commit[..12]
    }
}

/// About what an environment weighs: what comes down, and what it takes on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Weight {
    pub down: u64,
    pub disk: u64,
}

const fn megabytes(down: u64, disk: u64) -> Weight {
    Weight { down: down * 1_000_000, disk: disk * 1_000_000 }
}

/// The weight on the system DuoWave is built for.
const fn on_system(mac: Weight, windows: Weight, linux: Weight) -> Weight {
    if cfg!(target_os = "macos") {
        mac
    } else if cfg!(windows) {
        windows
    } else {
        linux
    }
}

/// An environment of Python that uv builds from a lockfile inside some sources (install.rs, `sync_args`).
#[derive(Debug, Clone, Copy)]
pub struct Environment {
    pub sources: &'static Sources,
    /// The project's folder inside the sources; empty — the sources' own.
    pub project: &'static str,
    /// The package to build of a project that holds several.
    pub package: Option<&'static str>,
    /// Packages of the lockfile this computer leaves out.
    pub without: fn() -> Vec<&'static str>,
    /// What the sources build without.
    pub program: Option<Program>,
    pub weight: Weight,
}

/// A program that is in a package's published wheel and not in its sources (install.rs, `program`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Program {
    pub wheel: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    /// Its path in the wheel, the same in the environment's folder of packages.
    pub path: &'static str,
}

/// One file of a model: its path in the repository, its size in bytes and its SHA-256.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelFile {
    pub path: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

/// A model's files at a pinned revision, laid out on the disk as Hugging Face's own cache does (model.rs).
#[derive(Debug, Clone, Copy)]
pub struct Weights {
    /// The repository on Hugging Face: `owner/name`.
    pub repo: &'static str,
    pub revision: &'static str,
    /// Where a file is, `{revision}` and `{path}` in the address.
    pub address: &'static str,
    pub files: &'static [ModelFile],
    /// The revisions pinned before, each with the files of today's list that it had otherwise. An update takes the
    /// others from its folder; a revision left out here only costs a new download.
    pub older: &'static [(&'static str, &'static [&'static str])],
}

impl Weights {
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }
}

/// A model that finds the place a press goes to. Its server speaks Dexter's protocol (server.rs, `probe`), since the
/// client that asks it is Dexter's on every system. Whether a computer takes it, and the words for what one lacks, are
/// machine.rs's.
#[derive(Debug, Clone, Copy)]
pub struct Model {
    /// Its folder in `touch/models`, and its name in the event log.
    pub id: &'static str,
    /// As the page and the voice name it.
    pub name: &'static str,
    pub server: Environment,
    pub weights: Weights,
    /// The server's command line after Python: on this port of 127.0.0.1, on this device. The server ends when its
    /// input closes, and never by itself.
    pub serve: fn(u16, Device) -> Vec<String>,
    /// The script of the trial answer on a card (trial.rs).
    pub trial: &'static str,
}

/// One model is one id.
impl PartialEq for Model {
    fn eq(&self, other: &Model) -> bool {
        self.id == other.id
    }
}

impl Eq for Model {}

/// Dexter's sources: tag v0.1.4 of github.com/Steelman-Labs/dexter, Apache-2.0 (the pins before it: v0.1.2, ea80ceb7,
/// and v0.1.0, 92e4d53e). The server is `src/server`, the client the workspace's package `dexter-mcp`. A new pin is
/// checked against mcp_launcher.py too, which names classes of Dexter's (the test `the_launcher_fits_the_pinned_dexter`)
/// and the words of `find_application` in capture.py («so its windows cannot be hidden», session.rs `NOT_HIDDEN`);
/// against the model's revision: the server reads its numbers from the model's `model_settings.json`; and against the
/// wheels of its release (`WAYLAND_X64`, `WAYLAND_ARM64`).
pub static DEXTER: Sources = Sources {
    commit: "12c36012eb2ea81563d4bdb9543193995ed29bfb",
    archive: "https://github.com/Steelman-Labs/dexter/archive/{commit}.tar.gz",
    tree_sha256: "cf7f6e099568ce7492eeaa44547df3a63f94e9e8b8b80550d48b20810cd85bbd",
};

/// The client: Dexter's MCP with the adapter of this system, and the Python both environments run on.
pub static CLIENT: Environment = Environment {
    sources: &DEXTER,
    project: "",
    package: Some("dexter-mcp"),
    without: Vec::new,
    program: match (cfg!(target_os = "linux"), cfg!(target_arch = "aarch64")) {
        (false, _) => None,
        (true, false) => Some(WAYLAND_X64),
        (true, true) => Some(WAYLAND_ARM64),
    },
    weight: on_system(megabytes(50, 140), megabytes(110, 290), megabytes(70, 180)),
};

/// What sees the screen on Wayland, for Dexter's package of Linux: a small C program that its sources build without
/// (hatch_build.py). This one file is taken and not the wheel: uv puts no such wheel on a Linux older than the one it
/// was made on, where X11 needs nothing of it (machine.rs, `GLIBC_LEAST`).
const WAYLAND_X64: Program = Program {
    wheel: "https://github.com/Steelman-Labs/dexter/releases/download/v0.1.4/\
            dexter_adapter_linux-0.1.4-py3-none-manylinux_2_39_x86_64.whl",
    size: 46_854,
    sha256: "60f97f75a39a0b10dd555e9fc0fc4857534f33a67ad79cc194dcfc98fecb7a4e",
    path: "dexter_adapter_linux/wayland/dexter-wayland-capture",
};
const WAYLAND_ARM64: Program = Program {
    wheel: "https://github.com/Steelman-Labs/dexter/releases/download/v0.1.4/\
            dexter_adapter_linux-0.1.4-py3-none-manylinux_2_39_aarch64.whl",
    size: 46_694,
    sha256: "2a78f2b0f72ca16ca1ab934965e1c278ece5012eb50b3544c777c01222bdd80f",
    path: WAYLAND_X64.path,
};

/// Dexter-1 0.8B of Steelman Labs (Apache-2.0) at a revision of 18.12.2026. It goes with the sources: since v0.1.3 the
/// server takes from `model_settings.json` when a step is over and when a scroll counts, and this revision has the
/// numbers Steelman Labs serves the model with (0.6 and 0.05; the one before had 0.9 and 0.5).
pub static DEXTER_1: Model = Model {
    id: "dexter-1",
    name: "Dexter-1",
    server: Environment {
        sources: &DEXTER,
        project: "src/server",
        package: None,
        without: dexter_server_without,
        program: None,
        // Read from the packages of the lockfile (23.12.2026): on Windows PyTorch alone is 2.9 GB to download.
        weight: on_system(megabytes(510, 1_730), megabytes(3_200, 5_500), megabytes(4_550, 8_460)),
    },
    weights: Weights {
        repo: "SteelmanLabs/Dexter-1-0.8B",
        revision: "af3ca1d275c6dbde87c8848fa14e76214d22e91e",
        address: "https://huggingface.co/SteelmanLabs/Dexter-1-0.8B/resolve/{revision}/{path}",
        files: DEXTER_1_FILES,
        older: &[("145b45ae6225c1623f0da38c93705b7cb0a6a4c6", &["model_settings.json"])],
    },
    serve: dexter_serve,
    trial: include_str!("trial.py"),
};

/// The launcher (launcher.py): ends the server when DuoWave's pipe closes, then runs Dexter's own command line.
const DEXTER_LAUNCHER: &str = include_str!("launcher.py");

/// Left alone, the server stops itself after 15 minutes without use (since v0.1.4). Its sleep is the keeper's here (30
/// minutes unless chosen, or never), and a server that ended by itself would count as a fall: `--keep-running`.
fn dexter_serve(port: u16, device: Device) -> Vec<String> {
    let port = port.to_string();
    [
        "-c",
        DEXTER_LAUNCHER,
        "serve",
        "--host",
        "127.0.0.1",
        "--port",
        &port,
        "--device",
        device.torch(),
        "--keep-running",
    ]
    .map(str::to_string)
    .to_vec()
}

/// Linux: `evdev`, brought by LeRobot's keyboard control, comes only as sources and needs a compiler; nothing of
/// Dexter's imports it. The faster kernels of the model's attention (`flash-linear-attention` over `triton`) compile
/// themselves with the computer's own C compiler as they run: without one the model would not answer at all, and left
/// out it takes PyTorch's own way, as on Windows, where the lockfile has none of them. `fla-core` goes with them: the
/// module `fla` is its, and the model's library takes the faster way wherever it finds that module and a card.
fn dexter_server_without() -> Vec<&'static str> {
    if !cfg!(target_os = "linux") {
        return Vec::new();
    }
    let compiler =
        ["gcc", "clang"].iter().any(|name| ["/usr/bin", "/usr/local/bin"].iter().any(|dir| in_folder(dir, name)));
    linux_without(compiler)
}

fn in_folder(dir: &str, name: &str) -> bool {
    std::path::Path::new(dir).join(name).exists()
}

fn linux_without(compiler: bool) -> Vec<&'static str> {
    match compiler {
        true => vec!["evdev"],
        false => vec!["evdev", "flash-linear-attention", "fla-core", "triton"],
    }
}

/// Every file the server reads, and the license that comes with the weights.
const DEXTER_1_FILES: &[ModelFile] = &[
    ModelFile {
        path: "LICENSE",
        size: 11358,
        sha256: "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
    },
    ModelFile {
        path: "config.json",
        size: 26,
        sha256: "8adea425017f5883b9a8ea1471edf623332891faf003e018a4356bdaed88d53f",
    },
    ModelFile {
        path: "model_settings.json",
        size: 309,
        sha256: "146b585d31163b9bcbf77fc222749784cab5456b2e82eda86dbd9467027a5f3c",
    },
    ModelFile {
        path: "pretrained_model/config.json",
        size: 883,
        sha256: "95caed4e8ce6f4f0ffd008975ebe009c558ef317a85d4a817bb670e5d35fa63e",
    },
    ModelFile {
        path: "pretrained_model/model.safetensors",
        size: 4_433_456_944,
        sha256: "55ba0e092d13f1369c4c2966d5d9c35be05011b38d0451a3bd19b5839fa13639",
    },
    ModelFile {
        path: "pretrained_model/policy_preprocessor_step_5_normalizer_processor.safetensors",
        size: 368,
        sha256: "3f72decee9d0bb0ae2d22153de5542b74efdc28b8c1eadd04c51876bf231101c",
    },
    ModelFile {
        path: "processor/chat_template.jinja",
        size: 7755,
        sha256: "273d8e0e683b885071fb17e08d71e5f2a5ddfb5309756181681de4f5a1822d80",
    },
    ModelFile {
        path: "processor/config.json",
        size: 2584,
        sha256: "84670ee6ab7185bc4b4fe7a65a9d4fc86ea7196ec994b26fc6102b19887cca93",
    },
    ModelFile {
        path: "processor/merges.txt",
        size: 3_353_259,
        sha256: "a9d356d7bdf1ef4949e3e748e95b8e10ad9d4e2e838eddc38a0a7b6b94d1db8d",
    },
    ModelFile {
        path: "processor/preprocessor_config.json",
        size: 390,
        sha256: "27225450ac9c6529872ee1924fcb0962ff5634834f817040f444118116f4e516",
    },
    ModelFile {
        path: "processor/tokenizer.json",
        size: 12_807_982,
        sha256: "5f9e4d4901a92b997e463c1f46055088b6cca5ca61a6522d1b9f64c4bb81cb42",
    },
    ModelFile {
        path: "processor/tokenizer_config.json",
        size: 16709,
        sha256: "49e2b6e395f959f077f1e992b338919c0d4a9732fc6e613995e06557f843500c",
    },
    ModelFile {
        path: "processor/video_preprocessor_config.json",
        size: 385,
        sha256: "7768af27c1fafa9cc9011c1dc20067e03f8915e03b63504550e11d5066986d13",
    },
    ModelFile {
        path: "processor/vocab.json",
        size: 6_722_759,
        sha256: "ce99b4cb2983d118806ce0a8b777a35b093e2000a503ebde25853284c9dfa003",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pins_are_full_commits_revisions_and_hashes() {
        let hex = |text: &str, long: usize| text.len() == long && text.chars().all(|c| c.is_ascii_hexdigit());
        assert!(hex(DEXTER.commit, 40) && hex(DEXTER.tree_sha256, 64));
        assert_eq!(DEXTER.short(), "12c36012eb2e");
        let weights = &DEXTER_1.weights;
        assert!(hex(weights.revision, 40));
        assert!(weights.files.iter().all(|file| hex(file.sha256, 64)));
        assert!(weights.address.contains(weights.repo));
        let mut paths: Vec<&str> = weights.files.iter().map(|file| file.path).collect();
        paths.dedup();
        assert_eq!(paths.len(), weights.files.len());
        for (revision, changed) in weights.older {
            assert!(hex(revision, 40) && *revision != weights.revision);
            assert!(changed.iter().all(|path| paths.contains(path)));
        }
        for program in [WAYLAND_X64, WAYLAND_ARM64] {
            assert!(hex(program.sha256, 64) && program.wheel.ends_with(".whl") && !program.wheel.contains(' '));
        }
    }

    #[test]
    fn the_files_add_up_to_the_weights_and_the_small_files() {
        assert_eq!(DEXTER_1.weights.bytes(), 4_456_381_711);
    }

    #[test]
    fn dexter_serves_this_computer_only_and_on_its_device() {
        let args = (DEXTER_1.serve)(8765, Device::Mlx);
        assert_eq!(args[0], "-c");
        assert!(args[1].contains("sys.stdin.buffer.read()") && args[1].contains("os._exit(0)"));
        assert_eq!(&args[2..], ["serve", "--host", "127.0.0.1", "--port", "8765", "--device", "mlx", "--keep-running"]);
        // The card is chosen by the environment (server.rs, `env_of`): the program sees only that one.
        assert!((DEXTER_1.serve)(1, Device::Cuda(3)).contains(&"cuda:0".to_string()));
    }

    #[test]
    fn a_linux_with_no_compiler_gets_the_model_without_its_compiled_kernels() {
        assert_eq!(linux_without(true), ["evdev"]);
        assert_eq!(linux_without(false), ["evdev", "flash-linear-attention", "fla-core", "triton"]);
    }
}
