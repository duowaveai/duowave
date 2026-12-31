//! The voice models on disk, as the voice server scans them (tts-server/server.py): tts-server/models/<card id>/
//! holds a Piper `.onnx` with its `.onnx.json`, or one Silero `.pt`. Everything that touches these files is here,
//! and every path is checked to stay inside the folder: card ids and file names come from a remote registry and
//! from uploads.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures::{Stream, StreamExt};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

use crate::utils::http::why_failed;

/// Where downloads may come from: the showcase's and the open registry's hosts, over HTTPS.
pub const ALLOWED_HOSTS: &[&str] = &["huggingface.co", "models.silero.ai"];

/// The largest file we take: the biggest Piper voices are ~120 MB, Silero ~100 MB.
pub const MAX_MODEL_BYTES: u64 = 1_500_000_000;
pub const MAX_UPLOAD_BYTES: u64 = 500_000_000;

/// How long a file sent by hand may take, as Node's default requestTimeout bounded the request: a sender that
/// vanished mid-file (a phone that left the Wi-Fi) leaves no half file and no busy Silero slot behind.
pub const UPLOAD_DEADLINE: Duration = Duration::from_secs(300);

/// A card id or a file name: letters, digits, dot, dash, underscore; never `..`, never a path.
pub fn safe_name(name: &str) -> bool {
    let bytes = name.as_bytes();
    let Some((first, rest)) = bytes.split_first() else {
        return false;
    };
    bytes.len() <= 128
        && first.is_ascii_alphanumeric()
        && rest.iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
        && !name.contains("..")
}

/// A URL of the catalog's hosts, over https.
pub fn allowed_url(url: Option<&str>) -> bool {
    let Some(url) = url else {
        return false;
    };
    match url::Url::parse(url) {
        Ok(parsed) => parsed.scheme() == "https" && parsed.host_str().is_some_and(|host| ALLOWED_HOSTS.contains(&host)),
        Err(_) => false,
    }
}

/// How far a download is: bytes so far, and the whole when the server said it.
#[derive(Debug, Default)]
pub struct Progress {
    pub bytes: AtomicU64,
    pub total: AtomicU64,
}

impl Progress {
    /// What is to come in all, known before the first file: the files' own sizes do not change it then.
    pub fn expect(&self, total: u64) {
        self.total.store(total, Ordering::Relaxed);
    }

    pub fn bytes(&self) -> u64 {
        self.bytes.load(Ordering::Relaxed)
    }

    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }
}

/// Whether a download may come from a URL.
pub type UrlCheck = Arc<dyn Fn(&str) -> bool + Send + Sync>;

pub struct ModelFiles {
    root: PathBuf,
    /// Where downloads may come from: the showcase's and the registry's hosts (a test serves its own).
    allowed: UrlCheck,
}

impl ModelFiles {
    pub fn new(root: impl AsRef<Path>) -> ModelFiles {
        ModelFiles::with_check(root, Arc::new(|url: &str| allowed_url(Some(url))))
    }

    pub fn with_check(root: impl AsRef<Path>, allowed: UrlCheck) -> ModelFiles {
        let root = root.as_ref();
        ModelFiles { root: std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf()), allowed }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether a model's URL is one this folder downloads from.
    pub fn allows(&self, url: Option<&str>) -> bool {
        url.is_some_and(|url| (self.allowed)(url))
    }

    /// The folder of a card, checked to be inside the models folder.
    pub fn folder(&self, id: &str) -> Result<PathBuf, String> {
        if !safe_name(id) {
            return Err(format!("not a model id: {id}"));
        }
        let folder = self.root.join(id);
        if !folder.starts_with(&self.root) || folder == self.root {
            return Err(format!("outside the models folder: {id}"));
        }
        Ok(folder)
    }

    pub fn path(&self, id: &str, file: &str) -> Result<PathBuf, String> {
        if !safe_name(file) {
            return Err(format!("not a model file: {file}"));
        }
        Ok(self.folder(id)?.join(file))
    }

    /// Installed: the model file is there and, for Piper, its config beside it — what the voice server needs.
    pub fn installed(&self, id: &str, file: Option<&str>) -> bool {
        let Some(file) = file else {
            return false;
        };
        if !safe_name(id) || !safe_name(file) {
            return false;
        }
        match self.path(id, file) {
            Ok(path) => {
                path.exists()
                    && !with_suffix(&path, REMOVE_MARK).exists()
                    && (!file.ends_with(".onnx") || with_suffix(&path, ".json").exists())
            }
            Err(_) => false,
        }
    }

    /// A model from its URL: every file to `.part` first, renamed only when all of them are whole — the config
    /// before the model, so a model file on disk always has its config. A cancel or a failure leaves nothing.
    pub async fn download(
        &self,
        id: &str,
        file: &str,
        url: &str,
        progress: &Progress,
        cancel: &CancellationToken,
    ) -> Result<(), String> {
        if !(self.allowed)(url) {
            return Err(format!("downloads come from {} over https only", ALLOWED_HOSTS.join(", ")));
        }
        let target = self.path(id, file)?;
        let folder = self.folder(id)?;
        std::fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        let part = with_suffix(&target, ".part");
        let json_part = with_suffix(&target, ".json.part");
        // Whatever ends the download — done, failed, canceled, dropped — no half file stays.
        let _cleanup = Cleanup { parts: vec![part.clone(), json_part.clone()], folder };
        let mut whole = Vec::new();
        if file.ends_with(".onnx") {
            pull(&format!("{url}.json"), &json_part, None, cancel).await?;
            whole.push((json_part.clone(), with_suffix(&target, ".json")));
        }
        pull(url, &part, Some(progress), cancel).await?;
        // Taken again after it was given up while busy: it stays now.
        let _ = std::fs::remove_file(with_suffix(&target, REMOVE_MARK));
        whole.push((part, target));
        for (part, whole) in &whole {
            std::fs::rename(part, whole).map_err(|error| format!("{}: {error}", whole.display()))?;
        }
        tracing::info!("models: {id}/{file} downloaded");
        Ok(())
    }

    /// The files a model needs beside its own (Pokka's dictionaries and voices, GigaEdge's), before the model file comes:
    /// `(path in the card's folder, URL)`. The model file goes last (`download`), so a model on disk has them all.
    pub async fn download_beside(
        &self,
        id: &str,
        beside: &[(String, String)],
        progress: &Progress,
        cancel: &CancellationToken,
    ) -> Result<(), String> {
        let folder = self.folder(id)?;
        for (path, url) in beside {
            if !(self.allowed)(url) {
                return Err(format!("downloads come from {} over https only", ALLOWED_HOSTS.join(", ")));
            }
            if !path.split('/').all(safe_name) {
                return Err(format!("not a model file: {path}"));
            }
            let target = folder.join(path);
            if target.exists() {
                continue;
            }
            let home = target.parent().unwrap_or(&folder);
            std::fs::create_dir_all(home).map_err(|error| format!("{}: {error}", home.display()))?;
            let part = with_suffix(&target, ".part");
            let _cleanup = Cleanup { parts: vec![part.clone()], folder: home.to_path_buf() };
            pull(url, &part, Some(progress), cancel).await?;
            std::fs::rename(&part, &target).map_err(|error| format!("{}: {error}", target.display()))?;
        }
        Ok(())
    }

    /// The files beside a model gone, with the folders they leave empty: after the model's own.
    pub fn remove_beside(&self, id: &str, beside: &[(String, String)]) {
        let Ok(folder) = self.folder(id) else { return };
        for (path, _) in beside.iter().filter(|(path, _)| path.split('/').all(safe_name)) {
            let target = folder.join(path);
            let _ = std::fs::remove_file(&target);
            for home in target.ancestors().skip(1).take_while(|home| home.starts_with(&folder)) {
                remove_if_empty(home);
            }
        }
    }

    /// A model's files gone, and its folder when nothing else is in it. On Windows a file the voice server still
    /// has open cannot go (os error 32 — Silero v4 while v5 replaced it, test 21.11); it is marked instead
    /// (`<file>.remove`): not installed from now on, skipped by the voice server's next read of the folder, and
    /// removed once free — by `remove` again or by `cleanup` at the next start. `Later` says so.
    pub fn remove(&self, id: &str, file: &str) -> Result<Removed, String> {
        let target = self.path(id, file)?;
        let removed = remove_or_mark(&target, |path| std::fs::remove_file(path), is_busy)?;
        if removed == Removed::Gone {
            remove_if_empty(&self.folder(id)?);
        }
        tracing::info!(
            "models: {id}/{file} {}",
            if removed == Removed::Gone { "removed" } else { "busy; marked for removal" }
        );
        Ok(removed)
    }

    /// A Silero file sent by hand, into the card's folder: streamed to `.part`, at most MAX_UPLOAD_BYTES, within
    /// UPLOAD_DEADLINE.
    pub async fn place<S, E>(&self, id: &str, file: &str, body: S) -> Result<(), String>
    where
        S: Stream<Item = Result<Bytes, E>> + Unpin,
        E: std::fmt::Display,
    {
        if !file.ends_with(".pt") {
            return Err("a Silero model is a .pt file".into());
        }
        let target = self.path(id, file)?;
        let folder = self.folder(id)?;
        std::fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        let part = with_suffix(&target, ".part");
        let _cleanup = Cleanup { parts: vec![part.clone()], folder };
        tokio::time::timeout(UPLOAD_DEADLINE, write_limited(body, &part, None, MAX_UPLOAD_BYTES, None))
            .await
            .map_err(|_| crate::tr!(services::did_not_arrive, seconds = UPLOAD_DEADLINE.as_secs()))??;
        std::fs::rename(&part, &target).map_err(|error| format!("{}: {error}", target.display()))?;
        Ok(())
    }

    /// What a crash or a restart mid-download left: half files, never loaded, only taking space.
    pub fn cleanup(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut folders: Vec<(String, PathBuf)> = entries
            .filter_map(Result::ok)
            .filter(|entry| std::fs::metadata(entry.path()).is_ok_and(|meta| meta.is_dir()))
            .map(|entry| (entry.file_name().to_string_lossy().into_owned(), entry.path()))
            .collect();
        folders.sort();
        let mut removed = Vec::new();
        for (name, folder) in folders {
            let Ok(files) = std::fs::read_dir(&folder) else {
                continue;
            };
            let mut halves: Vec<String> = files
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|file| file.ends_with(".part"))
                .collect();
            halves.sort();
            for half in halves {
                if remove_quietly(&folder.join(&half)).is_ok() {
                    removed.push(format!("{name}/{half}"));
                }
            }
            // What was given up while the voice server held it (Windows): it is free at a start.
            let Ok(files) = std::fs::read_dir(&folder) else {
                continue;
            };
            let mut marked: Vec<String> = files
                .filter_map(Result::ok)
                .filter_map(|entry| entry.file_name().to_string_lossy().strip_suffix(REMOVE_MARK).map(str::to_string))
                .collect();
            marked.sort();
            for file in marked {
                match remove_or_mark(&folder.join(&file), |path| std::fs::remove_file(path), is_busy) {
                    Ok(Removed::Gone) => removed.push(format!("{name}/{file}")),
                    Ok(Removed::Later) => {
                        tracing::warn!("models: {name}/{file} is still busy; removed at a later start")
                    }
                    Err(error) => tracing::warn!("models: {name}/{file} not removed: {error}"),
                }
            }
            remove_if_empty(&folder);
        }
        removed
    }
}

/// The mark beside a model file that could not go while it was open: `v4_ru.pt.remove`.
pub const REMOVE_MARK: &str = ".remove";

/// How a removal went: gone, or marked to go once the file is free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removed {
    Gone,
    Later,
}

/// Windows' «the file is used by another process» (ERROR_SHARING_VIOLATION 32, ERROR_LOCK_VIOLATION 33): Unix lets an
/// open file go, Windows does not.
fn is_busy(error: &std::io::Error) -> bool {
    cfg!(windows) && busy_code(error.raw_os_error())
}

fn busy_code(code: Option<i32>) -> bool {
    matches!(code, Some(32 | 33))
}

/// The model file and its config gone, or — when the model file is busy — marked to go later. The config goes
/// either way; a Piper voice without it is not a voice to the server. The mark goes with the file.
fn remove_or_mark(
    target: &Path,
    remove: impl Fn(&Path) -> std::io::Result<()>,
    busy: impl Fn(&std::io::Error) -> bool,
) -> Result<Removed, String> {
    let mark = with_suffix(target, REMOVE_MARK);
    let config = with_suffix(target, ".json");
    let quietly = |path: &Path| match remove(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    };
    let result = match quietly(target) {
        Ok(()) => {
            let _ = std::fs::remove_file(&mark);
            Removed::Gone
        }
        Err(error) if busy(&error) => {
            std::fs::write(&mark, b"").map_err(|error| format!("{}: {error}", mark.display()))?;
            Removed::Later
        }
        Err(error) => return Err(format!("{}: {error}", target.display())),
    };
    match quietly(&config) {
        Err(error) if !busy(&error) => Err(format!("{}: {error}", config.display())),
        _ => Ok(result),
    }
}

/// `path` with `suffix` after its whole name: `x.onnx` → `x.onnx.json`.
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(suffix);
    PathBuf::from(name)
}

/// A file gone; one that was not there is fine.
fn remove_quietly(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn remove_if_empty(folder: &Path) {
    // Already gone, or not readable: nothing to do.
    if let Ok(mut entries) = std::fs::read_dir(folder) {
        if entries.next().is_none() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

/// The half files of a download or an upload, removed however it ends, and the card's folder when it is empty.
struct Cleanup {
    parts: Vec<PathBuf>,
    folder: PathBuf,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for part in &self.parts {
            let _ = remove_quietly(part);
        }
        remove_if_empty(&self.folder);
    }
}

/// The last part of a URL: what an error names.
fn file_of(url: &str) -> &str {
    url.rsplit('/').next().unwrap_or(url)
}

fn megabytes(bytes: u64) -> u64 {
    (bytes as f64 / 1_048_576.0).round() as u64
}

async fn pull(url: &str, file: &Path, progress: Option<&Progress>, cancel: &CancellationToken) -> Result<(), String> {
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err("canceled".into()),
        response = crate::utils::http::client().get(url).send() => response.map_err(|error| why_failed(&error))?,
    };
    if !response.status().is_success() {
        return Err(format!("HTTP {} for {}", response.status().as_u16(), file_of(url)));
    }
    // Redirects end on the hosts' CDNs: the first hop is what we check, the size is what we bound.
    let total = response.content_length().unwrap_or(0);
    if total > MAX_MODEL_BYTES {
        return Err(crate::tr!(services::file_size_mb, file = file_of(url), size = megabytes(total)));
    }
    if let Some(progress) = progress {
        let _ = progress.total.compare_exchange(0, total, Ordering::Relaxed, Ordering::Relaxed);
    }
    let body = response.bytes_stream().map(|chunk| chunk.map_err(|error| why_failed(&error)));
    write_limited(body, file, progress, MAX_MODEL_BYTES, Some(cancel)).await
}

/// Streams a body into a file, failing past `max` bytes: a download or an upload never fills the disk.
async fn write_limited<S, E>(
    mut body: S,
    file: &Path,
    progress: Option<&Progress>,
    max: u64,
    cancel: Option<&CancellationToken>,
) -> Result<(), String>
where
    S: Stream<Item = Result<Bytes, E>> + Unpin,
    E: std::fmt::Display,
{
    let out = tokio::fs::File::create(file).await.map_err(|error| format!("{}: {error}", file.display()))?;
    let mut out = tokio::io::BufWriter::with_capacity(1 << 20, out);
    let mut seen: u64 = 0;
    loop {
        let next = match cancel {
            Some(cancel) => tokio::select! {
                _ = cancel.cancelled() => return Err("canceled".into()),
                next = body.next() => next,
            },
            None => body.next().await,
        };
        let Some(chunk) = next else {
            break;
        };
        let chunk = chunk.map_err(|error| error.to_string())?;
        seen += chunk.len() as u64;
        if let Some(progress) = progress {
            progress.bytes.fetch_add(chunk.len() as u64, Ordering::Relaxed);
        }
        if seen > max {
            return Err(crate::tr!(services::over_size_mb, size = megabytes(max)));
        }
        out.write_all(&chunk).await.map_err(|error| format!("{}: {error}", file.display()))?;
    }
    out.flush().await.map_err(|error| format!("{}: {error}", file.display()))?;
    out.into_inner().sync_all().await.map_err(|error| format!("{}: {error}", file.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    use axum::routing::get;
    use axum::Router;

    /// A host for the files: a voice's model, and its config, which comes after `json_delay`.
    async fn serve(json_delay: Duration) -> String {
        let router = Router::new().route(
            "/{name}",
            get(move |axum::extract::Path(name): axum::extract::Path<String>| async move {
                if name.ends_with(".onnx.json") {
                    tokio::time::sleep(json_delay).await;
                    return (axum::http::StatusCode::OK, Bytes::from_static(br#"{"audio": {}}"#));
                }
                if name.ends_with(".onnx") {
                    return (axum::http::StatusCode::OK, Bytes::from(vec![7u8; 64 * 1024]));
                }
                (axum::http::StatusCode::NOT_FOUND, Bytes::new())
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        format!("http://{address}")
    }

    fn files(root: &Path, base: &str) -> ModelFiles {
        let base = base.to_string();
        ModelFiles::with_check(root, Arc::new(move |url: &str| url.starts_with(&base)))
    }

    #[test]
    fn takes_only_plain_names_and_the_hosts_of_the_catalog_over_https() {
        assert!(safe_name("ru_RU-denis-medium.onnx"));
        assert!(!safe_name("../evil.pt"));
        assert!(!safe_name("a/b"));
        assert!(!safe_name(".."));
        assert!(!safe_name(""));
        assert!(!safe_name(&"a".repeat(129)));
        assert!(allowed_url(Some("https://huggingface.co/rhasspy/x.onnx")));
        assert!(!allowed_url(Some("http://huggingface.co/x.onnx")));
        assert!(!allowed_url(Some("https://evil.example/x.onnx")));
        assert!(!allowed_url(None));
        let root = tempfile::tempdir().unwrap();
        assert!(ModelFiles::new(root.path()).folder("../outside").is_err());
    }

    #[tokio::test]
    async fn installs_a_piper_voice_whole_the_model_and_its_config_never_one_without_the_other() {
        let root = tempfile::tempdir().unwrap();
        let base = serve(Duration::ZERO).await;
        let progress = Progress::default();
        let files = files(root.path(), &base);
        files
            .download("piper-x", "x.onnx", &format!("{base}/x.onnx"), &progress, &CancellationToken::new())
            .await
            .unwrap();
        assert!(files.installed("piper-x", Some("x.onnx")));
        assert_eq!(progress.bytes(), 64 * 1024);
        assert_eq!(progress.total(), 64 * 1024);
        let config = std::fs::read_to_string(root.path().join("piper-x/x.onnx.json")).unwrap();
        assert!(config.contains("audio"));
    }

    #[tokio::test]
    async fn leaves_nothing_behind_when_a_download_is_canceled() {
        let root = tempfile::tempdir().unwrap();
        let base = serve(Duration::from_secs(2)).await;
        let cancel = CancellationToken::new();
        let stop = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            stop.cancel();
        });
        let result = files(root.path(), &base)
            .download("piper-y", "y.onnx", &format!("{base}/y.onnx"), &Progress::default(), &cancel)
            .await;
        assert!(result.is_err());
        assert!(!root.path().join("piper-y").exists());
    }

    #[tokio::test]
    async fn refuses_what_does_not_come_from_the_catalog_hosts() {
        let root = tempfile::tempdir().unwrap();
        let base = serve(Duration::ZERO).await;
        let error = ModelFiles::new(root.path())
            .download("piper-z", "z.onnx", &format!("{base}/z.onnx"), &Progress::default(), &CancellationToken::new())
            .await
            .unwrap_err();
        assert!(error.contains("https"), "{error}");
        assert!(!root.path().join("piper-z").exists());
    }

    #[tokio::test]
    async fn the_files_beside_a_model_come_first_and_go_with_it() {
        let root = tempfile::tempdir().unwrap();
        let base = serve(Duration::ZERO).await;
        let files = files(root.path(), &base);
        let home = root.path().join("pokka-mini");
        let beside = |paths: &[&str]| -> Vec<(String, String)> {
            paths.iter().map(|path| (path.to_string(), format!("{base}/x.onnx.json"))).collect()
        };
        let good = beside(&["voices/presets/ru.safetensors", "config.json"]);
        files.download_beside("pokka-mini", &good, &Progress::default(), &CancellationToken::new()).await.unwrap();
        assert!(home.join("voices/presets/ru.safetensors").is_file() && home.join("config.json").is_file());
        assert!(!files.installed("pokka-mini", Some("model.safetensors")), "the model itself is not here yet");
        std::fs::write(root.path().join("other.pt"), "x").unwrap();
        let out = beside(&["../other.pt"]);
        assert!(files
            .download_beside("pokka-mini", &out, &Progress::default(), &CancellationToken::new())
            .await
            .is_err());
        files.remove_beside("pokka-mini", &out);
        assert!(root.path().join("other.pt").exists(), "a path out of the folder is not touched");
        files.remove_beside("pokka-mini", &good);
        assert!(!home.exists());
    }

    #[test]
    fn removes_a_silero_model_without_a_config_of_its_own_and_its_folder() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("silero")).unwrap();
        std::fs::write(root.path().join("silero/v4_ru.pt"), "x").unwrap();
        let files = ModelFiles::new(root.path());
        assert!(files.installed("silero", Some("v4_ru.pt")));
        assert_eq!(files.remove("silero", "v4_ru.pt").unwrap(), Removed::Gone);
        assert!(!root.path().join("silero").exists());
    }

    /// Windows, test 21.11: «v4_ru.pt: … занят другим процессом (os error 32)» when v5 replaced it. A busy file is
    /// marked, counts as gone, and goes at the next start.
    #[test]
    fn a_busy_model_file_is_marked_and_goes_at_the_next_start() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("silero")).unwrap();
        let model = root.path().join("silero/v4_ru.pt");
        std::fs::write(&model, "x").unwrap();
        let busy_remove = |path: &Path| {
            if path.extension().is_some_and(|ext| ext == "pt") {
                Err(std::io::Error::from_raw_os_error(32))
            } else {
                std::fs::remove_file(path)
            }
        };
        let any_busy = |error: &std::io::Error| busy_code(error.raw_os_error());
        assert_eq!(remove_or_mark(&model, busy_remove, any_busy).unwrap(), Removed::Later);
        let files = ModelFiles::new(root.path());
        assert!(model.exists(), "still there, held");
        assert!(!files.installed("silero", Some("v4_ru.pt")), "but not a model any more");
        // The next start: free now.
        assert_eq!(files.cleanup(), vec!["silero/v4_ru.pt"]);
        assert!(!root.path().join("silero").exists());
        // Another error is said as it is.
        std::fs::create_dir_all(root.path().join("silero")).unwrap();
        std::fs::write(&model, "x").unwrap();
        let denied = |_: &Path| Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
        assert!(remove_or_mark(&model, denied, any_busy).is_err());
        assert!(!busy_code(Some(2)) && busy_code(Some(33)));
    }

    /// Windows, for real: the voice server (Python) holds the model open without letting it be deleted — Windows
    /// answers os error 32. The file is marked, no longer installed, survives a start while still held, and goes at
    /// the first start after it is let go.
    #[cfg(windows)]
    #[test]
    fn a_model_file_another_program_holds_is_marked_and_goes_once_let_go() {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 1;
        const FILE_SHARE_WRITE: u32 = 2;
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("silero")).unwrap();
        let model = root.path().join("silero/v4_ru.pt");
        std::fs::write(&model, "x").unwrap();
        // As Python's open() holds a file: shared for reading and writing, not for deleting.
        let held =
            std::fs::OpenOptions::new().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(&model).unwrap();
        let files = ModelFiles::new(root.path());
        assert!(std::fs::remove_file(&model).is_err_and(|error| is_busy(&error)), "Windows refuses an open file");
        assert_eq!(files.remove("silero", "v4_ru.pt").unwrap(), Removed::Later);
        assert!(model.exists() && with_suffix(&model, REMOVE_MARK).exists());
        assert!(!files.installed("silero", Some("v4_ru.pt")));
        assert!(files.cleanup().is_empty(), "still held at this start");
        drop(held);
        assert_eq!(files.cleanup(), vec!["silero/v4_ru.pt"]);
        assert!(!root.path().join("silero").exists());
    }

    #[tokio::test]
    async fn takes_a_silero_file_by_hand_only_as_a_pt_and_clears_the_halves_a_crash_left() {
        let root = tempfile::tempdir().unwrap();
        let files = ModelFiles::new(root.path());
        let body = || futures::stream::iter([Ok::<_, std::io::Error>(Bytes::from_static(b"torch"))]);
        files.place("silero", "v4_ru.pt", body()).await.unwrap();
        assert!(files.installed("silero", Some("v4_ru.pt")));
        let error = files.place("silero", "evil.sh", body()).await.unwrap_err();
        assert!(error.contains(".pt"), "{error}");
        std::fs::create_dir_all(root.path().join("piper-half")).unwrap();
        std::fs::write(root.path().join("piper-half/h.onnx.part"), "x").unwrap();
        assert_eq!(files.cleanup(), vec!["piper-half/h.onnx.part"]);
        assert!(!root.path().join("piper-half").exists());
    }
}
