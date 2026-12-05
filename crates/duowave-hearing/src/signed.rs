//! The core's data from the program's server, signed with minisign by the program's keys, the way DuoWave's store
//! catalog is: the file at an address and its signature beside it (`<address>.minisig`). A copy is used only when a
//! key signed it. It is kept with its signature in the program's data folder and checked again whenever it is read.

use std::path::{Path, PathBuf};
use std::time::Duration;

use minisign_verify::{PublicKey, Signature};

/// The longest a copy may be: the catalog and the packs are a few hundred kilobytes.
const LIMIT: usize = 4 * 1024 * 1024;

/// A file and the signature that holds for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub data: Vec<u8>,
    /// minisign's own text of the signature.
    pub signature: String,
}

/// Why a copy is not taken.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SignedError {
    #[error("a key does not read: {0}")]
    Key(String),
    #[error("{url}: {error}")]
    Fetch { url: String, error: String },
    #[error("{url}: HTTP {status}")]
    Http { url: String, status: u16 },
    #[error("{0}: larger than a copy may be")]
    TooLarge(String),
    #[error("{0}: no valid signature by the program's keys")]
    Unsigned(String),
}

/// The keys from minisign's base64 lines, or from a `.pub` file's text (its comment line is skipped).
pub fn public_keys(keys: &[String]) -> Result<Vec<PublicKey>, SignedError> {
    keys.iter()
        .flat_map(|key| key.lines())
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with("untrusted comment:"))
        .map(|line| PublicKey::from_base64(line).map_err(|error| SignedError::Key(format!("{line}: {error}"))))
        .collect()
}

/// Whether one of the keys signed the bytes.
pub fn verify(keys: &[PublicKey], data: &[u8], signature: &str) -> bool {
    let Ok(signature) = Signature::decode(signature) else { return false };
    keys.iter().any(|key| key.verify(data, &signature, false).is_ok())
}

/// The file at `url` and its signature, fetched with the program's client; only when one of the keys signed it.
pub async fn fetch(http: &reqwest::Client, url: &str, keys: &[PublicKey]) -> Result<Signed, SignedError> {
    let data = get(http, url).await?;
    let signature = get(http, &format!("{url}.minisig")).await?;
    let signature = String::from_utf8(signature).map_err(|_| SignedError::Unsigned(url.to_string()))?;
    if !verify(keys, &data, &signature) {
        return Err(SignedError::Unsigned(url.to_string()));
    }
    Ok(Signed { data, signature })
}

async fn get(http: &reqwest::Client, url: &str) -> Result<Vec<u8>, SignedError> {
    let failed = |error: reqwest::Error| SignedError::Fetch { url: url.to_string(), error: error.to_string() };
    let response = http.get(url).timeout(Duration::from_secs(60)).send().await.map_err(failed)?;
    let status = response.status();
    if !status.is_success() {
        return Err(SignedError::Http { url: url.to_string(), status: status.as_u16() });
    }
    if response.content_length().is_some_and(|length| length > LIMIT as u64) {
        return Err(SignedError::TooLarge(url.to_string()));
    }
    let bytes = response.bytes().await.map_err(failed)?;
    if bytes.len() > LIMIT {
        return Err(SignedError::TooLarge(url.to_string()));
    }
    Ok(bytes.to_vec())
}

fn signature_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(".minisig");
    path.with_file_name(name)
}

/// Keeps a copy and its signature (the signature last: a copy without its signature is never read).
pub fn keep(path: &Path, signed: &Signed) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let signature = signature_path(path);
    let _ = std::fs::remove_file(&signature);
    write_whole(path, &signed.data)?;
    write_whole(&signature, signed.signature.as_bytes())
}

fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut part = path.as_os_str().to_os_string();
    part.push(".part");
    let part = PathBuf::from(part);
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path)
}

/// A kept copy, when one of the keys still signs it.
pub fn read_kept(path: &Path, keys: &[PublicKey]) -> Option<Signed> {
    let data = std::fs::read(path).ok()?;
    let signature = std::fs::read_to_string(signature_path(path)).ok()?;
    verify(keys, &data, &signature).then_some(Signed { data, signature })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A key pair of the tests' own and a way to sign with it.
    pub(crate) struct TestKey(minisign::KeyPair);

    impl TestKey {
        pub(crate) fn new() -> TestKey {
            TestKey(minisign::KeyPair::generate_unencrypted_keypair().unwrap())
        }

        pub(crate) fn public(&self) -> String {
            self.0.pk.to_base64()
        }

        pub(crate) fn keys(&self) -> Vec<PublicKey> {
            public_keys(&[self.public()]).unwrap()
        }

        pub(crate) fn sign(&self, data: &[u8]) -> String {
            minisign::sign(Some(&self.0.pk), &self.0.sk, std::io::Cursor::new(data), None, None).unwrap().to_string()
        }
    }

    #[test]
    fn a_copy_counts_only_with_a_signature_by_one_of_the_keys() {
        let ours = TestKey::new();
        let other = TestKey::new();
        let signature = ours.sign(b"hello");
        assert!(verify(&ours.keys(), b"hello", &signature));
        assert!(!verify(&ours.keys(), b"hello!", &signature), "other bytes");
        assert!(!verify(&other.keys(), b"hello", &signature), "another key");
        let both = [other.keys(), ours.keys()].concat();
        assert!(verify(&both, b"hello", &signature), "any of the keys");
        assert!(!verify(&ours.keys(), b"hello", "not a signature"));
        assert!(public_keys(&["nope".to_string()]).is_err());
        let pub_file = format!("untrusted comment: minisign public key\n{}\n", ours.public());
        assert_eq!(public_keys(&[pub_file]).unwrap().len(), 1);
    }

    #[test]
    fn a_kept_copy_is_read_only_while_its_signature_holds() {
        let key = TestKey::new();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kept/models.json");
        let signed = Signed { data: b"{}".to_vec(), signature: key.sign(b"{}") };
        keep(&path, &signed).unwrap();
        assert_eq!(read_kept(&path, &key.keys()), Some(signed));
        std::fs::write(&path, b"{\"changed\": true}").unwrap();
        assert_eq!(read_kept(&path, &key.keys()), None, "changed since");
        assert_eq!(read_kept(&dir.path().join("none.json"), &key.keys()), None);
    }

    #[tokio::test]
    async fn a_fetched_copy_needs_its_signature_beside_it() {
        use axum::routing::get;
        let key = TestKey::new();
        let body = b"{\"version\": 2}".to_vec();
        let signature = key.sign(&body);
        let wrong = TestKey::new().sign(&body);
        let app = axum::Router::new()
            .route(
                "/good.json",
                get({
                    let body = body.clone();
                    move || async move { body }
                }),
            )
            .route("/good.json.minisig", get(move || async move { signature }))
            .route(
                "/bad.json",
                get({
                    let body = body.clone();
                    move || async move { body }
                }),
            )
            .route("/bad.json.minisig", get(move || async move { wrong }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let http = crate::test_http();
        let good = fetch(&http, &format!("http://{address}/good.json"), &key.keys()).await.unwrap();
        assert_eq!(good.data, body);
        let bad = fetch(&http, &format!("http://{address}/bad.json"), &key.keys()).await;
        assert!(matches!(bad, Err(SignedError::Unsigned(_))), "{bad:?}");
        let missing = fetch(&http, &format!("http://{address}/none.json"), &key.keys()).await;
        assert!(matches!(missing, Err(SignedError::Http { status: 404, .. })), "{missing:?}");
    }
}
