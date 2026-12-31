//! `duowave`: the voice gateway.
//!
//!   duowave                   serve (the default)
//!   duowave serve             the same
//!   duowave health            whether the gateway on PORT answers /health (exit 0) or not (exit 1)
//!   duowave update [--check]  look for a new version in the feed and install it (restart the gateway after)
//!   duowave version           print the version
//!   duowave station …         the gateway on the station itself: install, point the voice, status, remove
//!                             (`duowave station help`)
//!   duowave panel setup       the panel's first password, from stdin, to this device's own gateway over loopback
//!                             (`duowave panel help`)
//!   duowave plugin …          the workshop in a terminal: new (from a template or OpenAPI), test, install
//!
//! The developer's commands (src/tools):
//!
//!   duowave replay <file.in.ogg> [--no-asr] [--wav out.wav]   a recorded request through the speech pipeline
//!   duowave journal [--all]                                   the session journal live, one line per event
//!   duowave animations [journal dir] [content dir]            light animations from the relay journals
//!   duowave call-sim [--url …] [--play voice.wav] [--record heard.wav] [--answer-after 1500] [--call "Мама"]
//!                                                             a station for our calls (PC build)
//!   duowave livekit-token --name "Мама" [--days 30]           a LiveKit room access for an app (PC build)
//!   duowave set-from-plugin <plugin> <out> --id p-…          a Claude plugin's folder as a catalog set's folder

// A program without unwinding tables cannot unwind (build.rs, `without_unwind_tables`).
#[cfg(all(no_unwind_tables, panic = "unwind"))]
compile_error!("the profile `station` goes without unwinding tables: it must abort at a panic (`panic = \"abort\"`)");

/// The station's memory (Lite 2: ~120 MB free and no swap). musl's own allocator (mallocng) never gave back what a
/// burst left broken up: the panel's lists, a dozen requests at once from the computer, took the gateway from 15 to
/// 57 MB in an hour (16.11.2026), and the apps' budget is what is left. mimalloc, told to purge freed pages at once and
/// not to commit its arenas ahead, stayed at ~19 MB under the same requests in a container with the station's build
/// and data. Only in the station's build for the station: a PC keeps its system's allocator.
///
/// And no transparent huge pages. Where the kernel gives them to everybody (`always`), one touched page of 4 KB takes
/// 2 MB, and the kernel puts together again what the allocator has just given back: 26 ready phrases of our own voice
/// left 76 MB held instead of 25, a talk of a few answers 49 to 63 instead of 23 (29.12.2026, in a container;
/// docs/plans/station-huge-pages.md). A Lite 2's own kernel has none: this keeps a container's numbers true to it.
#[cfg(all(feature = "station", target_env = "musl"))]
#[global_allocator]
static MEMORY: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// mimalloc v3's options by number (include/mimalloc.h, `mi_option_e`): the crate names only the older ones.
#[cfg(all(feature = "station", target_env = "musl"))]
mod station_memory {
    const ARENA_EAGER_COMMIT: libmimalloc_sys::mi_option_t = 4;
    const PURGE_DELAY: libmimalloc_sys::mi_option_t = 15;

    /// The kernel's word on huge pages: `always [madvise] never`, the chosen one in brackets; no file where it has none.
    const HUGE_PAGES: &str = "/sys/kernel/mm/transparent_hugepage/enabled";
    /// linux/prctl.h, since Linux 3.15.
    const PR_SET_THP_DISABLE: core::ffi::c_int = 41;

    extern "C" {
        fn prctl(option: core::ffi::c_int, ...) -> core::ffi::c_int;
    }

    /// No huge pages for this process and the programs it starts (the apps' own). mimalloc has an option for the same,
    /// but reads it before `main`. False: the kernel knows no such thing, so it gives none either.
    pub fn no_huge_pages() -> bool {
        let (on, none): (core::ffi::c_ulong, core::ffi::c_ulong) = (1, 0);
        // SAFETY: prctl(2) with this option takes numbers alone and touches no memory of ours.
        unsafe { prctl(PR_SET_THP_DISABLE, on, none, none, none) == 0 }
    }

    /// What the kernel would have given, for the log.
    pub fn kernels_huge_pages() -> String {
        std::fs::read_to_string(HUGE_PAGES).map_or_else(|_| "none".into(), |word| word.trim().to_string())
    }

    /// Freed pages go back to the system at once (the default waits 10 ms, ×10 for arenas), and an arena is committed
    /// as it is used. What was there before, for the log: MIMALLOC_* in the environment shows here.
    pub fn tune() -> (i64, i64) {
        // SAFETY: plain option setters of the allocator, before any thread of ours.
        unsafe {
            let before = (
                libmimalloc_sys::mi_option_get(PURGE_DELAY) as i64,
                libmimalloc_sys::mi_option_get(ARENA_EAGER_COMMIT) as i64,
            );
            libmimalloc_sys::mi_option_set(PURGE_DELAY, 0);
            libmimalloc_sys::mi_option_set(ARENA_EAGER_COMMIT, 0);
            before
        }
    }
}

fn main() -> anyhow::Result<()> {
    // The worker of the agent's Linux machine (duowave-pc, own_agent/worker.rs): this same program, before anything
    // else, as its fence takes a process of one thread.
    #[cfg(feature = "agent-machine")]
    if let Some(ended) = duowave::computer::agent_machine_worker() {
        std::process::exit(ended);
    }
    #[cfg(all(feature = "station", target_env = "musl"))]
    let memory_was = (station_memory::no_huge_pages(), station_memory::tune());
    #[cfg(not(all(feature = "station", target_env = "musl")))]
    let memory_was = ();
    // The computer's floor says it is here first: before the configuration is read, a password asked, a station set up.
    duowave::computer::install();
    // A Mac calls itself «этот Мак», every other computer «этот компьютер» (src/locale/text.rs).
    duowave::locale::text::speak_of_a_mac(duowave::core::build::own_os() == Some("mac"));
    // A recognition worker of this program's own gateway (src/speech/asr/local): nothing else starts in it.
    #[cfg(feature = "local-asr")]
    if duowave::speech::asr::local::is_worker_invocation() {
        std::process::exit(duowave::speech::asr::local::run_worker());
    }
    let command = std::env::args().nth(1).unwrap_or_else(|| "serve".into());
    match command.as_str() {
        "version" | "--version" | "-V" => {
            println!("duowave {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "serve" => match take_update() {
            Some(order) => Err(put_update_in(&order)),
            None => serve(memory_was),
        },
        "health" => health(),
        "update" => update(std::env::args().any(|arg| arg == "--check")),
        "station" => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            std::process::exit(duowave::placement::cli::command(&args));
        }
        "panel" => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            // On a station, its installed gateway's port: the program knows the station's files, access does not.
            let station = duowave::placement::station_fs::StationFs::real();
            let here = duowave::access::cli::Here { station_port: station.is_station().then(|| station.port()) };
            std::process::exit(duowave::access::cli::command(&args, here));
        }
        // An encrypted copy of the home and the home back from one (docs/plans/self-host.md, stage 1).
        cmd @ ("backup" | "restore") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            std::process::exit(duowave::home_copy::command(cmd, &args));
        }
        "plugin" => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            std::process::exit(duowave::plugins::workshop::cli::command(&args));
        }
        tool if duowave::tools::COMMANDS.contains(&tool) => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            std::process::exit(duowave::tools::command(tool, &args));
        }
        other => {
            eprintln!(
                "duowave: unknown command {other:?} (serve, health, update, version, station, panel, plugin, backup, restore, \
                 {})",
                duowave::tools::COMMANDS.join(", ")
            );
            std::process::exit(2);
        }
    }
}

#[cfg(all(feature = "station", target_env = "musl"))]
type MemoryWas = (bool, (i64, i64));
#[cfg(not(all(feature = "station", target_env = "musl")))]
type MemoryWas = ();

/// `duowave serve --take-update <order>`: the order an update of the station is put in by.
fn take_update() -> Option<std::path::PathBuf> {
    let mut args = std::env::args_os().skip(2);
    (args.next()? == duowave::updates::take::OPTION).then(|| args.next().map(Into::into))?
}

/// The station's update put in by this process alone — no configuration, no database, no server: a few megabytes where
/// the gateway held tens (docs/plans/station-update-low-memory.md, part 2). It becomes the new version, or the one on
/// the disk again; returns only when neither starts.
fn put_update_in(order: &std::path::Path) -> anyhow::Error {
    duowave::init_logging(None);
    anyhow::anyhow!("update: {}", duowave::updates::take::run(order))
}

fn serve(memory_was: MemoryWas) -> anyhow::Result<()> {
    duowave::init_logging(None);
    #[cfg(all(feature = "station", target_env = "musl"))]
    {
        let (no_huge_pages, (purge_delay, eager_commit)) = memory_was;
        tracing::info!(
            "memory: mimalloc, freed pages back at once (purge delay {purge_delay} → 0 ms, arena eager commit \
             {eager_commit} → 0), huge pages {} (the kernel's: {})",
            if no_huge_pages { "off" } else { "not turned off" },
            station_memory::kernels_huge_pages()
        );
    }
    #[cfg(not(all(feature = "station", target_env = "musl")))]
    let () = memory_was;
    // One process-wide TLS provider: ring, the same on the station and on a PC.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let env = duowave::config::Env::from_process();
    tracing::info!("{}", env.read_line());
    duowave::config::data_dir::prepare_data_dir(&env)?;
    let config = duowave::config::Config::load(&env)?;
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let served = runtime.block_on(duowave::app::run(config));
    // A blocking task still at work (a file, a disk's sweep) does not hold the end: a runtime dropped waits for them all.
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    served
}

fn runtime() -> anyhow::Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread().enable_all().build()?)
}

/// For Docker's HEALTHCHECK and service managers: the gateway on this machine's PORT answers /health.
fn health() -> anyhow::Result<()> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let config = duowave::config::Config::load(&duowave::config::Env::from_process())?;
    let url = format!("http://127.0.0.1:{}/health", config.app.port);
    let answered = runtime()?.block_on(async {
        duowave::utils::http::client()
            .get(&url)
            .timeout(std::time::Duration::from_secs(5))
            .send()
            .await
            .map(|response| response.status().is_success())
            .unwrap_or(false)
    });
    if !answered {
        eprintln!("duowave: no answer from {url}");
        std::process::exit(1);
    }
    Ok(())
}

/// `duowave update`: the same check and install as the panel's «Обновить», from the console.
fn update(check_only: bool) -> anyhow::Result<()> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let config = duowave::config::Config::load(&duowave::config::Env::from_process())?;
    let updates =
        std::sync::Arc::new(duowave::updates::UpdatesService::new(&config, duowave::core::events::EventBus::new()));
    match runtime()?.block_on(updates.update_from_console(check_only)) {
        Ok(message) => {
            println!("{message}");
            Ok(())
        }
        Err(problem) => {
            eprintln!("duowave update: {problem}");
            std::process::exit(1);
        }
    }
}
