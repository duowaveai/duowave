//! `duowave backup` and `duowave restore` (docs/plans/self-host.md, stage 1): the home's database and its secrets'
//! key in one file sealed with a passphrase (secrets/backup.rs), to keep off the server, and the home back from it on
//! a new one. The backup reads only: the gateway may go on serving meanwhile, nothing migrates. The restore writes
//! into an empty place only, with the gateway stopped: it never covers a home that is there.
//!
//! ```text
//! duowave backup --to home.dwb              # or --to - : the copy on standard output
//! duowave restore --from home.dwb           # or --from - : the copy on standard input
//! ```
//!
//! The passphrase: DUOWAVE_BACKUP_PASSPHRASE, else typed (twice for a backup). The key: SECRETS_KEY_FILE, else
//! `secrets.key` beside the database.

use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};

use crate::secrets::backup::{open_copy, seal_copy, snapshot, SHORTEST};
use crate::secrets::secret_box::{key_from_text, key_text, load_key_file, KEY_FILE};
use crate::storage::db::DB_FILE;
use crate::utils::files::owner_only;

/// `backup` or `restore`, its arguments after it: 0 when done, else the reason on standard error and 1 (2 for a
/// command line that is not one).
pub fn command(name: &str, args: &[String]) -> i32 {
    let flag = |flag: &str| args.iter().position(|arg| arg == flag).and_then(|at| args.get(at + 1)).cloned();
    let done = match (name, flag("--to"), flag("--from")) {
        ("backup", Some(to), _) => backup(&to),
        ("restore", _, Some(from)) => restore(&from),
        _ => {
            eprintln!("usage: duowave backup --to <file|->  ·  duowave restore --from <file|->");
            return 2;
        }
    };
    match done {
        Ok(said) => {
            eprintln!("{said}");
            0
        }
        Err(why) => {
            eprintln!("duowave {name}: {why}");
            1
        }
    }
}

/// Where the home is: its state folder and its key's file.
struct Places {
    state: PathBuf,
    key: PathBuf,
}

fn places() -> Result<Places, String> {
    let config = crate::config::Config::load(&crate::config::Env::from_process()).map_err(|error| error.to_string())?;
    let state = config.skills.state_dir.ok_or("STATE_DIR is empty: this home is kept in memory, nothing to copy")?;
    let key = match config.app.secrets_key_file {
        Some(file) => file,
        None if config.app.secrets_in_keychain => {
            return Err(
                "the key is in this Mac's Keychain: copies are for a gateway that keeps its key in a file".into()
            )
        }
        None => state.join(KEY_FILE),
    };
    Ok(Places { state, key })
}

fn passphrase(twice: bool) -> Result<String, String> {
    if let Ok(given) = std::env::var("DUOWAVE_BACKUP_PASSPHRASE") {
        return Ok(given);
    }
    let ask = |question: &str| crate::access::cli::hidden(question).map_err(|error| format!("no passphrase: {error}"));
    let first = ask(&format!("Passphrase of the copy (at least {SHORTEST} characters): "))?;
    if twice && ask("The same once more: ")? != first {
        return Err("the two passphrases differ".into());
    }
    Ok(first)
}

fn backup(to: &str) -> Result<String, String> {
    if to == "-" && std::io::stdout().is_terminal() {
        return Err("the copy is binary: send it to a file (--to home.dwb, or > home.dwb)".into());
    }
    let places = places()?;
    let database = places.state.join(DB_FILE);
    if !database.exists() {
        return Err(format!("no database in {}", places.state.display()));
    }
    let key = load_key_file(&places.key).map_err(|error| error.to_string())?;
    let passphrase = passphrase(true)?;
    // The database's own consistent copy, read whole, then gone: only the sealed copy leaves.
    let temporary = std::env::temp_dir().join(format!("duowave-copy-{}.sqlite", crate::utils::ids::random_hex(6)));
    let read = snapshot(&database, &temporary)
        .map_err(|error| format!("the database could not be copied: {error}"))
        .and_then(|()| std::fs::read(&temporary).map_err(|error| error.to_string()));
    let _ = std::fs::remove_file(&temporary);
    let read = read?;
    let sealed = seal_copy(&passphrase, &key_text(&key.key), &read).map_err(|error| error.to_string())?;
    if to == "-" {
        std::io::stdout().lock().write_all(&sealed).map_err(|error| error.to_string())?;
    } else {
        write_owner_only(Path::new(to), &sealed)?;
    }
    Ok(format!(
        "The copy is made: the database ({} KB) and the secrets' key, sealed with the passphrase. Keep it off this \
         server, and the passphrase apart from it.",
        read.len() / 1024
    ))
}

fn restore(from: &str) -> Result<String, String> {
    let places = places()?;
    let database = places.state.join(DB_FILE);
    if database.exists() {
        return Err(format!(
            "a home is already in {}: stop the gateway and move {DB_FILE} aside first, nothing is written over",
            places.state.display()
        ));
    }
    let mut copy = Vec::new();
    if from == "-" {
        std::io::stdin().lock().read_to_end(&mut copy).map_err(|error| error.to_string())?;
    } else {
        copy = std::fs::read(from).map_err(|error| format!("{from}: {error}"))?;
    }
    let (key, data) = open_copy(&passphrase(false)?, &copy).map_err(|error| error.to_string())?;
    let key = key_from_text(&key).ok_or("the copy holds no key")?;
    for folder in [Some(places.state.as_path()), places.key.parent()].into_iter().flatten() {
        std::fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    }
    // A key already in its place is kept, the same one only: another would leave the copy's secrets unreadable.
    match load_key_file(&places.key) {
        Ok(there) if there.key == key => {}
        Ok(_) => {
            return Err(format!(
                "{} holds another key: move it aside first, the copy's secrets open only with its own",
                places.key.display()
            ))
        }
        Err(_) if places.key.exists() => return Err(format!("{} cannot be read", places.key.display())),
        Err(_) => write_owner_only(&places.key, format!("{}\n", key_text(&key)).as_bytes())?,
    }
    write_owner_only(&database, &data)?;
    let checked: String = rusqlite::Connection::open(&database)
        .and_then(|connection| connection.query_row("PRAGMA quick_check", [], |row| row.get(0)))
        .map_err(|error| format!("the restored database does not read: {error}"))?;
    if checked != "ok" {
        return Err(format!("the restored database is damaged: {checked}"));
    }
    Ok(format!(
        "The home is back in {}, its key in {}. Start the gateway: it brings the database up to its version itself.",
        places.state.display(),
        places.key.display()
    ))
}

/// A file written beside its place, readable by the owner only, then put in place.
fn write_owner_only(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = file.file_name().ok_or_else(|| format!("{}: not a file", file.display()))?;
    let temporary = file.with_file_name(format!(".{}.tmp", name.to_string_lossy()));
    let mut written = std::fs::File::create(&temporary).map_err(|error| format!("{}: {error}", file.display()))?;
    owner_only(&temporary);
    written.write_all(bytes).and_then(|()| written.sync_all()).map_err(|error| error.to_string())?;
    std::fs::rename(&temporary, file).map_err(|error| format!("{}: {error}", file.display()))?;
    Ok(())
}
