//! What recognition on this computer tells a person, in DuoWave's words: the texts the panel showed before the
//! hearing core moved out into crates/duowave-hearing. The core says what happened (`Say`). These are DuoWave's texts
//! for it: the translated ones go through `tr!` as before, the rest stay Russian as they were.

use duowave_hearing::local::download::{DownloadError, Fault};
use duowave_hearing::local::protocol::WorkerFault;
use duowave_hearing::says::{Crash, Exit, Say, Wording};

/// DuoWave's wording of the hearing core.
pub struct DuoWaveWords;

impl Wording for DuoWaveWords {
    fn say(&self, what: &Say) -> String {
        match what {
            Say::NoModelChosen => crate::tr!("модель распознавания не выбрана"),
            Say::Loading => crate::tr!("модель распознавания загружается"),
            Say::StillDownloading { done_mb, total_mb } => crate::tr!(
                "модель распознавания ещё скачивается ({done} из {total} МБ)",
                done = done_mb,
                total = total_mb
            ),
            Say::NoSuchModel { model } => crate::tr!(
                "Модели «{model}» нет для распознавания на этом компьютере — выберите другую.",
                model = model
            ),
            Say::ProcessorLacks { features } => crate::tr!(
                "Распознавание на этом компьютере не запустится: процессору не хватает команд {features}. Выберите другое распознавание в настройках голоса.",
                features = features
            ),
            Say::DownloadFailed { error } => crate::tr!("Модель не скачалась: {error}", error = error),
            Say::Download(error) => download_error(error),
            Say::KeepsFailing { count, why } => {
                crate::tr!("распознавание падало {count} раза за 5 минут: {why}", count = count, why = why)
            }
            Say::Stopped => "распознавание остановлено вместе со шлюзом".to_string(),
            Say::WorkerEnded => "исполнитель распознавания закончился сам".to_string(),
            Say::WorkerDidNotStart { error } => format!("исполнитель распознавания не запустился: {error}"),
            Say::WrongAnswer { answer } => format!("исполнитель ответил не то: {answer}"),
            Say::WorkerDied { error } => format!("исполнитель распознавания упал ({error})"),
            Say::WorkerHung { seconds } => format!("исполнитель распознавания завис (нет ответа {seconds} с)"),
            Say::Worker { fault, error } => match fault {
                WorkerFault::EngineDidNotStart => format!("движок распознавания не запустился: {error}"),
                WorkerFault::ModelDidNotLoad => format!("модель не загрузилась: {error}"),
                WorkerFault::NoModel => "модель не загружена".to_string(),
            },
            Say::Exit(exit) => exit_text(exit),
            Say::ExitUnknown { error } => format!("код выхода не узнать: {error}"),
        }
    }
}

/// A download's trouble in DuoWave's words (a model's, the built-in agent's machine's).
pub fn download_error(error: &DownloadError) -> String {
    match error {
        DownloadError::Cancelled => "остановлено".to_string(),
        DownloadError::NoSpace { need_mb, free_mb } => {
            format!("на диске свободно {free_mb} МБ, а нужно ещё {need_mb} МБ")
        }
        DownloadError::NoFolder => "нет папки для модели".to_string(),
        DownloadError::Io { path, error } => format!("{path}: {error}"),
        DownloadError::GaveUp(fault) => format!("модель не скачалась: {}", fault_text(fault)),
    }
}

fn fault_text(fault: &Fault) -> String {
    match fault {
        Fault::NoAddress => "нет адреса".to_string(),
        Fault::Io { path, error } => format!("{path}: {error}"),
        Fault::Network(error) => error.clone(),
        Fault::Http(code) => format!("HTTP {code}"),
        Fault::Refused { status, url } => format!("HTTP {status} — {url}"),
        Fault::Silent => "соединение замолчало".to_string(),
        Fault::TooBig => "файл больше, чем должен быть".to_string(),
        Fault::Short { have, total } => format!("пришло {have} из {total} байт"),
        Fault::Mismatch => "файл пришёл с другим содержимым (SHA-256 не совпал)".to_string(),
    }
}

/// A process's end in words, for the log: the exit code (Windows' crash statuses named), or the signal that ended it.
pub fn exit_words(status: &std::process::ExitStatus) -> String {
    exit_text(&Exit::of(status))
}

fn exit_text(exit: &Exit) -> String {
    match *exit {
        Exit::Signal { signal, crash: Some(crash) } => format!("сигнал {signal} — {}", crash_text(crash)),
        Exit::Signal { signal, crash: None } => format!("сигнал {signal}"),
        Exit::Status { status, crash: Some(crash), .. } => {
            format!("код выхода 0x{status:08X} — {}", crash_text(crash))
        }
        Exit::Status { code, status, crash: None } => format!("код выхода {code} (0x{status:08X})"),
        Exit::Code(code) => format!("код выхода {code}"),
        Exit::NoCode => "без кода выхода".to_string(),
    }
}

fn crash_text(crash: Crash) -> &'static str {
    match crash {
        Crash::IllegalInstructionInBuild => "процессор не знает команду из этой сборки (нет AVX2 или AVX-512?)",
        Crash::IllegalInstruction => "процессор не знает команду из этой сборки",
        Crash::AccessViolation => "обращение к чужой памяти",
        Crash::OutOfMemory => "не хватило памяти",
        Crash::StackOverflow => "переполнение стека",
        Crash::DllMissing => "нет нужной DLL",
        Crash::DllFunctionMissing => "в DLL нет нужной функции",
        Crash::DllInitFailed => "DLL не запустилась",
        Crash::Abort => "аварийная остановка (abort)",
        Crash::Killed => "убит системой (нехватка памяти?)",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts are the ones the panel and the log showed before the core moved out (supervisor.rs, download.rs).
    #[test]
    fn the_words_are_the_ones_duowave_had() {
        assert_eq!(
            exit_text(&Exit::Signal { signal: 4, crash: Crash::of_signal(4) }),
            "сигнал 4 — процессор не знает команду из этой сборки"
        );
        assert_eq!(
            exit_text(&Exit::Status {
                code: 0xC000_001Du32 as i32,
                status: 0xC000_001D,
                crash: Crash::of_status(0xC000_001D)
            }),
            "код выхода 0xC000001D — процессор не знает команду из этой сборки (нет AVX2 или AVX-512?)"
        );
        assert_eq!(exit_text(&Exit::Status { code: 7, status: 7, crash: None }), "код выхода 7 (0x00000007)");
        assert_eq!(exit_text(&Exit::Code(1)), "код выхода 1");
        assert_eq!(
            download_error(&DownloadError::GaveUp(Fault::Refused { status: 404, url: "https://x/m.gguf".into() })),
            "модель не скачалась: HTTP 404 — https://x/m.gguf"
        );
        assert_eq!(
            download_error(&DownloadError::NoSpace { need_mb: 900, free_mb: 100 }),
            "на диске свободно 100 МБ, а нужно ещё 900 МБ"
        );
        let words = DuoWaveWords;
        assert_eq!(
            words.say(&Say::Worker { fault: WorkerFault::ModelDidNotLoad, error: "load x: gguf load error".into() }),
            "модель не загрузилась: load x: gguf load error"
        );
        assert_eq!(
            words.say(&Say::Worker { fault: WorkerFault::NoModel, error: String::new() }),
            "модель не загружена"
        );
        assert_eq!(words.say(&Say::WorkerHung { seconds: 30 }), "исполнитель распознавания завис (нет ответа 30 с)");
    }
}
