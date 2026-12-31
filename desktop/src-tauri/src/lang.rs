// The app's own words (tray, splash texts, notifications) in the language of the home: Russian or English.
// The home's language is the gateway's: it runs in this process and keeps it (`locale::text::household_now`); before it
// has one, its answer (`GET /api/v1/language`), and until then the system's.
// No language, or a language without a translation, is English.
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

const UNSET: u8 = 0;
const RU: u8 = 1;
const EN: u8 = 2;

/// The gateway's answer: UNSET until it gave one.
static HOME: AtomicU8 = AtomicU8::new(UNSET);
static SYSTEM: OnceLock<u8> = OnceLock::new();

fn code_of(language: &str) -> u8 {
    if language.trim().to_lowercase().starts_with("ru") {
        RU
    } else {
        EN
    }
}

fn system() -> u8 {
    *SYSTEM.get_or_init(|| system_language().map_or(EN, |language| code_of(&language)))
}

/// The system's first language as it names it ("ru-RU", "de_DE.UTF-8", "pt-BR"), if it says one: the app's own words
/// take only Russian or English of it, the gateway takes the whole of it for the home's first language.
pub fn system_language() -> Option<String> {
    let from_env = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|value| !value.is_empty() && value != "C" && value != "POSIX");
    #[cfg(target_os = "macos")]
    {
        // The first of the preferred languages ("ru-RU", "en-US"); a program started from the Dock has no LANG.
        let preferred = std::process::Command::new("defaults")
            .args(["read", "-g", "AppleLanguages"])
            .output()
            .ok()
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .and_then(|text| {
                text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
                    .find(|word| !word.is_empty())
                    .map(str::to_owned)
            });
        preferred.or(from_env)
    }
    // Windows has no LANG: the user's own locale ("de-DE").
    #[cfg(windows)]
    {
        from_env.or_else(sys_locale::get_locale)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        from_env
    }
}

/// Tests read the Russian texts.
fn current() -> u8 {
    if cfg!(test) {
        return RU;
    }
    if let Some(language) = duowave::locale::text::household_now() {
        return code_of(&language);
    }
    match HOME.load(Ordering::Relaxed) {
        UNSET => system(),
        known => known,
    }
}

/// The text in the current language: `t("по-русски", "in English")`.
pub fn t<'a>(ru: &'a str, en: &'a str) -> &'a str {
    if current() == RU {
        ru
    } else {
        en
    }
}

/// The same for a sentence about this computer: a Mac is called a Mac, every other computer «компьютер»
/// (docs/plans/hub-and-devices.md, «Words»).
pub fn on_a_mac<'a>(common: [&'a str; 2], mac: [&'a str; 2]) -> &'a str {
    let [ru, en] = if cfg!(target_os = "macos") { mac } else { common };
    t(ru, en)
}

/// Asks the gateway for the home's language; true when it changed the language the app speaks.
pub fn refresh_home(port: u16) -> bool {
    let before = current();
    let Some(language) = ask_gateway(port) else {
        return false;
    };
    HOME.store(language.as_deref().map_or(EN, code_of), Ordering::Relaxed);
    #[cfg(target_os = "macos")]
    if let Some(code) = language.as_deref() {
        keep_for_system(if code_of(code) == RU { "ru" } else { "en" });
    }
    current() != before
}

/// The app's own language for macOS (`AppleLanguages` of its domain), as «Language & Region» → «Applications» sets it:
/// the system's prompts (the microphone, the local network) take their texts from `<language>.lproj/InfoPlist.strings`
/// in it from the next start. Written only when it differs, so the home's language is not written at every start.
#[cfg(target_os = "macos")]
fn keep_for_system(code: &str) {
    const DOMAIN: &str = "app.duowave.desktop";
    let kept = std::process::Command::new("defaults")
        .args(["read", DOMAIN, "AppleLanguages"])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned());
    let first = kept.as_deref().and_then(|text| {
        text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .find(|word| !word.is_empty())
    });
    if first.is_some_and(|first| code_of(first) == code_of(code)) {
        return;
    }
    let _ = std::process::Command::new("defaults")
        .args(["write", DOMAIN, "AppleLanguages", "-array", code])
        .status();
}

/// Some(Some("ru")) the home has a language, Some(None) the gateway answered without one, None no answer.
fn ask_gateway(port: u16) -> Option<Option<String>> {
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_millis(800)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(3))).ok()?;
    let request =
        format!("GET /api/v1/language HTTP/1.0\r\nHost: 127.0.0.1:{port}\r\nAccept: application/json\r\n\r\n");
    stream.write_all(request.as_bytes()).ok()?;
    let mut response = Vec::new();
    stream.take(1 << 16).read_to_end(&mut response).ok()?;
    let response = String::from_utf8_lossy(&response);
    let (head, body) = response.split_once("\r\n\r\n")?;
    if head.split_whitespace().nth(1) != Some("200") {
        return None;
    }
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let language = json.pointer("/message/language")?;
    Some(language.as_str().map(str::to_owned))
}
