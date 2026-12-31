//! Build steps (the Station's protocol and the station's build carried inside are the crates' own:
//! crates/duowave-yandex-station/build.rs, crates/duowave-home/build.rs): the panel's files packed for the program, its
//! text gzip-compressed (an empty panel folder when the panel is not built, so the program still builds and then says
//! the panel is missing); for the station, a program without unwinding tables; and, for recognition on a Mac (feature
//! local-asr), clang's runtime that ggml-metal's version checks call.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let out = PathBuf::from(std::env::var("OUT_DIR")?);

    let panel = manifest.join("../panel/dist");
    if !panel.exists() {
        std::fs::create_dir_all(&panel)?;
    }
    println!("cargo:rerun-if-changed=../panel/dist");
    std::fs::write(out.join("panel_files.rs"), panel_files(&panel, &out)?)?;

    without_unwind_tables(&manifest, &out);
    link_clang_rt_osx();
    Ok(())
}

/// The station's program goes without unwinding tables (`.eh_frame`), about 4 MB of its flash: its profile aborts at a
/// panic, and nothing ever walks them. No flag of the compiler keeps them out, for the prebuilt standard library brings
/// them back in LTO, so the linker drops them. Only in the profile `station`, which cargo names its folder after; the
/// cfg `no_unwind_tables` stops a build where a panic still unwinds (src/main.rs).
fn without_unwind_tables(manifest: &Path, out: &Path) {
    println!("cargo:rustc-check-cfg=cfg(no_unwind_tables)");
    println!("cargo:rerun-if-changed=no-unwind-tables.ld");
    let target = std::env::var("TARGET").unwrap_or_default();
    let folders: Vec<_> = out.iter().collect();
    let station = folders.windows(2).any(|pair| pair[0] == target.as_str() && pair[1] == "station");
    if !station || std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("musl") {
        return;
    }
    let script = manifest.join("no-unwind-tables.ld");
    println!("cargo:rustc-link-arg-bin=duowave=-Wl,-T,{}", script.display());
    println!("cargo:rustc-cfg=no_unwind_tables");
}

/// ggml-metal (transcribe.cpp, feature local-asr) guards newer Metal calls with `@available`. Built for a macOS older
/// than the SDK — the app's minimum is 13.5 — clang turns those checks into calls to `__isPlatformVersionAtLeast` in
/// its runtime, libclang_rt.osx.a, which rustc does not link (`-nodefaultlibs`): the app's link failed without it
/// (12.11). Linked here, as Handy does; a build for the host's own macOS folds the checks away and needs nothing.
fn link_clang_rt_osx() {
    let mac = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    if !mac || std::env::var_os("CARGO_FEATURE_LOCAL_ASR").is_none() {
        return;
    }
    let resource_dir = std::process::Command::new("clang")
        .arg("--print-resource-dir")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_string());
    let Some(resource_dir) = resource_dir else {
        println!("cargo:warning=clang --print-resource-dir failed: libclang_rt.osx.a not linked");
        return;
    };
    let darwin = Path::new(&resource_dir).join("lib").join("darwin");
    if !darwin.join("libclang_rt.osx.a").exists() {
        println!("cargo:warning=no libclang_rt.osx.a in {}", darwin.display());
        return;
    }
    println!("cargo:rustc-link-search=native={}", darwin.display());
    println!("cargo:rustc-link-lib=static=clang_rt.osx");
}

/// How the files begin that a station's panel goes without: the PDF library and its worker (panel/src/results/pdf.tsx),
/// about 0.55 MB compressed, more than a block may add there.
const NOT_ON_A_STATION: [&str; 2] = ["assets/pdf-", "assets/pdf.worker"];

/// The panel's files for the program (src/panel/controller.rs): all of panel/dist in one blob, with a table of where
/// each file lies. A file that gzip makes smaller by an eighth or more — scripts, styles, pages, SVG — is kept
/// compressed at the best level, as a browser takes it; fonts in woff2 and PNG pictures are compressed already and stay
/// as they are. The station keeps the program on a small flash (docs/plans/home-and-helpers.md: +300 KB a block at
/// most), and the panel's 1.5 MB of text goes in as about 0.45 MB. An empty panel/dist packs to nothing.
///
/// A station's program goes without what only a big screen needs (`NOT_ON_A_STATION`), and says in `LEFT_OUT` what that
/// is: the panel asks for those files at the first PDF and shows its mark when they are not there.
fn panel_files(dist: &Path, out: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    panel_folder(dist, dist, &mut files)?;
    files.sort();
    let station = std::env::var_os("CARGO_FEATURE_STATION").is_some();
    let (left_out, files): (Vec<_>, Vec<_>) = files
        .into_iter()
        .partition(|(path, _)| station && NOT_ON_A_STATION.iter().any(|start| path.starts_with(start)));
    let mut blob = Vec::new();
    let mut code = String::from(
        "/// The panel's files packed from panel/dist, by path: where each lies in `BLOB` and whether it is gzip.\n\
         pub static FILES: &[Packed] = &[\n",
    );
    for (path, bytes) in files {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
        encoder.write_all(&bytes)?;
        let compressed = encoder.finish()?;
        let gzip = compressed.len() <= bytes.len() - bytes.len() / 8;
        let start = blob.len();
        blob.extend_from_slice(if gzip { &compressed } else { &bytes });
        writeln!(code, "    Packed {{ path: {path:?}, gzip: {gzip}, start: {start}, end: {} }},", blob.len())?;
    }
    let names: Vec<&String> = left_out.iter().map(|(path, _)| path).collect();
    writeln!(
        code,
        "];\n\n/// The panel's files this program goes without.\n\
         #[cfg_attr(not(test), allow(dead_code))]\n\
         pub static LEFT_OUT: &[&str] = &{names:?};"
    )?;
    code.push_str(
        "\n/// Every packed file's bytes, one after another.\n\
         pub static BLOB: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/panel.bin\"));\n",
    );
    std::fs::write(out.join("panel.bin"), blob)?;
    Ok(code)
}

/// Every file under `folder` with its path from `root`, `/` between the parts; links are followed, as rust-embed does.
fn panel_folder(
    root: &Path,
    folder: &Path,
    files: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), Box<dyn std::error::Error>> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            panel_folder(root, &path, files)?;
        } else if path.is_file() {
            let parts: Option<Vec<&str>> = path.strip_prefix(root)?.iter().map(|part| part.to_str()).collect();
            let relative = parts.ok_or_else(|| format!("panel/dist: {} is not UTF-8", path.display()))?.join("/");
            files.push((relative, std::fs::read(&path)?));
        }
    }
    Ok(())
}
