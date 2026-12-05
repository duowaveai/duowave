fn main() {
    // What the computer plays is recorded through Core Audio's process taps (cpal 0.18 and our own tap in
    // duowave-capture), functions a Mac has from macOS 14.2. Linked weakly, the app still starts on the older Macs it
    // supports (tauri.conf.json, `minimumSystemVersion` 13.5), where they are missing: `SystemSound::supported` says
    // no below 14.6 before anything calls them, so there call notes record the microphone alone.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,CoreAudio");
    }
    tauri_build::build()
}
