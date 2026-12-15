//! A person's codes for the sign-in from outside, and the devices that skip them (docs/plans/self-host-stage3.md,
//! 2.5). The codes' secret is sealed among the secrets (`totp:<user id>`, it moves with the home), the rest is in
//! `access_factors`; a device's mark `<id>.<secret>` is kept as the hash of its secret in `access_devices`. The codes
//! are set up at home only (the routes check it), and every change is an `access.factor` event (rule 4).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::totp;
use crate::course::{kinds, Event, How, NONE};
use crate::platform::http::ApiError;
use crate::secrets::SecretsService;
use crate::storage::Db;
use crate::utils::ids::random_hex;
use crate::utils::time::now_iso;

/// Where a person's secret is sealed.
pub fn totp_secret(user_id: &str) -> String {
    format!("totp:{user_id}")
}

/// Recovery codes made at once, each `RECOVERY_LETTERS` long.
pub const RECOVERY_CODES: usize = 10;
const RECOVERY_LETTERS: usize = 10;
/// No letters that read as others (i, l, o and the digits 0, 1).
const RECOVERY_ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
/// A setup begun waits this long for its first code.
const PENDING_MS: u64 = 10 * 60_000;
/// «Запомнить это устройство на 30 дней».
pub const DEVICE_MS: u64 = 30 * 86_400_000;
/// Marks one person keeps at most: the oldest goes first.
const DEVICES_MAX: usize = 20;

/// A person's codes as the panel shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FactorView {
    pub on: bool,
    pub recovery_left: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
}

/// A setup begun: the secret to type by hand and the address of its QR.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Begun {
    pub secret: String,
    pub uri: String,
}

/// A remembered device as its person sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<String>,
    pub expires_at: u64,
}

/// Which of the two was right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Proof {
    Code,
    Recovery,
}

pub struct FactorsService {
    db: Arc<Db>,
    secrets: Arc<SecretsService>,
    /// Setups begun and not confirmed yet: the person's new secret, and until when it waits.
    pending: Mutex<HashMap<String, (Vec<u8>, u64)>>,
}

fn sha256_hex(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

/// A recovery code as it is compared: its letters and digits, lower case.
fn recovery_key(code: &str) -> String {
    code.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

fn recovery_codes() -> Vec<String> {
    (0..RECOVERY_CODES)
        .map(|_| {
            let letters: String = (0..RECOVERY_LETTERS)
                .map(|_| char::from(RECOVERY_ALPHABET[rand::random_range(0..RECOVERY_ALPHABET.len())]))
                .collect();
            format!("{}-{}", &letters[..5], &letters[5..])
        })
        .collect()
}

impl FactorsService {
    pub fn new(db: Arc<Db>, secrets: Arc<SecretsService>) -> FactorsService {
        FactorsService { db, secrets, pending: Mutex::new(HashMap::new()) }
    }

    fn pending(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Vec<u8>, u64)>> {
        self.pending.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The person's secret, when their codes are on.
    fn secret(&self, user_id: &str) -> Option<Vec<u8>> {
        self.secrets.get(&totp_secret(user_id)).and_then(|stored| hex::decode(stored).ok())
    }

    /// The person has their codes on: the row and the sealed secret both.
    pub fn has(&self, user_id: &str) -> Result<bool, ApiError> {
        let row = self.db.with(|c| {
            c.query_row("SELECT 1 FROM access_factors WHERE user_id = ?1", params![user_id], |_| Ok(())).optional()
        })?;
        Ok(row.is_some() && self.secret(user_id).is_some())
    }

    /// Everyone who has codes on.
    pub fn with_codes(&self) -> Result<HashSet<String>, ApiError> {
        let ids: Vec<String> = self.db.with(|c| {
            let mut rows = c.prepare("SELECT user_id FROM access_factors")?;
            let ids = rows.query_map([], |row| row.get(0))?.collect::<rusqlite::Result<Vec<String>>>();
            ids
        })?;
        Ok(ids.into_iter().filter(|id| self.secret(id).is_some()).collect())
    }

    pub fn view(&self, user_id: &str) -> Result<FactorView, ApiError> {
        let row: Option<(String, String)> = self.db.with(|c| {
            c.query_row("SELECT recovery, created_at FROM access_factors WHERE user_id = ?1", params![user_id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()
        })?;
        Ok(match row.filter(|_| self.secret(user_id).is_some()) {
            Some((recovery, since)) => FactorView {
                on: true,
                recovery_left: serde_json::from_str::<Vec<String>>(&recovery).map(|left| left.len()).unwrap_or(0),
                since: Some(since),
            },
            None => FactorView { on: false, recovery_left: 0, since: None },
        })
    }

    /// A setup begun: a new secret, kept aside until its first code confirms it. The codes already on stay until then.
    pub fn begin(&self, user_id: &str, home: &str, person: &str, now: u64) -> Begun {
        let mut secret = vec![0u8; totp::SECRET_BYTES];
        rand::fill(&mut secret[..]);
        let begun = Begun { secret: totp::base32(&secret), uri: totp::otpauth(home, person, &secret) };
        let mut pending = self.pending();
        pending.retain(|_, (_, until)| *until > now);
        pending.insert(user_id.to_string(), (secret, now + PENDING_MS));
        begun
    }

    /// The first code of a setup begun: the secret sealed, the codes on, the recovery codes made — shown this once.
    /// None when the code is not right or no setup waits.
    pub fn confirm(&self, user_id: &str, code: &str, now: u64, actor: &str) -> Result<Option<Vec<String>>, ApiError> {
        let Some((secret, until)) = self.pending().get(user_id).cloned() else { return Ok(None) };
        if until <= now {
            self.pending().remove(user_id);
            return Ok(None);
        }
        let Some(step) = totp::check(&secret, code, now, 0) else { return Ok(None) };
        self.pending().remove(user_id);
        let codes = recovery_codes();
        let hashes: Vec<String> = codes.iter().map(|code| sha256_hex(&recovery_key(code))).collect();
        self.secrets.set(&totp_secret(user_id), Some(&hex::encode(&secret)))?;
        let recovery = serde_json::to_string(&hashes).map_err(ApiError::internal)?;
        let written = self.db.with(|c| {
            c.execute(
                "INSERT INTO access_factors (user_id, last_step, recovery, created_at) VALUES (?1, ?2, ?3, ?4) \
                 ON CONFLICT (user_id) DO UPDATE SET last_step = ?2, recovery = ?3, created_at = ?4",
                params![user_id, step as i64, recovery, now_iso()],
            )
        });
        if let Err(error) = written {
            let _ = self.secrets.delete(&totp_secret(user_id));
            return Err(error.into());
        }
        // A new secret: the devices remembered with the old one sign in with a code again.
        self.forget_devices(user_id)?;
        self.event(user_id, "on", actor);
        Ok(Some(codes))
    }

    /// The person's codes off (by themself, or reset by an admin): the secret, the row and the remembered devices go.
    /// False when they had none.
    pub fn off(&self, user_id: &str, change: &str, actor: &str) -> Result<bool, ApiError> {
        let had = self.db.with(|c| c.execute("DELETE FROM access_factors WHERE user_id = ?1", params![user_id]))?;
        let sealed = self.secrets.has(&totp_secret(user_id));
        if sealed {
            self.secrets.delete(&totp_secret(user_id))?;
        }
        self.forget_devices(user_id)?;
        self.pending().remove(user_id);
        if had > 0 || sealed {
            self.event(user_id, change, actor);
        }
        Ok(had > 0 || sealed)
    }

    /// New recovery codes in place of the ones left: shown this once. None when the codes are off.
    pub fn new_recovery(&self, user_id: &str, actor: &str) -> Result<Option<Vec<String>>, ApiError> {
        if !self.has(user_id)? {
            return Ok(None);
        }
        let codes = recovery_codes();
        let hashes: Vec<String> = codes.iter().map(|code| sha256_hex(&recovery_key(code))).collect();
        let recovery = serde_json::to_string(&hashes).map_err(ApiError::internal)?;
        self.db.with(|c| {
            c.execute("UPDATE access_factors SET recovery = ?1 WHERE user_id = ?2", params![recovery, user_id])
        })?;
        self.event(user_id, "recovery_new", actor);
        Ok(Some(codes))
    }

    /// A code (or a recovery code) of the person: which one was right, taken for good — a code's step is kept, a
    /// recovery code is used up. Two sign-ins with the same code: one wins.
    pub fn check(
        &self,
        user_id: &str,
        code: Option<&str>,
        recovery: Option<&str>,
        now: u64,
    ) -> Result<Option<Proof>, ApiError> {
        let Some(secret) = self.secret(user_id) else { return Ok(None) };
        let row: Option<(i64, String)> = self.db.with(|c| {
            c.query_row("SELECT last_step, recovery FROM access_factors WHERE user_id = ?1", params![user_id], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .optional()
        })?;
        let Some((last, left)) = row else { return Ok(None) };
        if let Some(code) = code.map(str::trim).filter(|code| !code.is_empty()) {
            let Some(step) = totp::check(&secret, code, now, last.max(0) as u64) else { return Ok(None) };
            let taken = self.db.with(|c| {
                c.execute(
                    "UPDATE access_factors SET last_step = ?1 WHERE user_id = ?2 AND last_step < ?1",
                    params![step as i64, user_id],
                )
            })?;
            return Ok((taken == 1).then_some(Proof::Code));
        }
        let Some(typed) = recovery.map(recovery_key).filter(|typed| typed.len() == RECOVERY_LETTERS) else {
            return Ok(None);
        };
        let typed = sha256_hex(&typed);
        let hashes: Vec<String> = serde_json::from_str(&left).unwrap_or_default();
        let mut kept = Vec::with_capacity(hashes.len());
        let mut found = false;
        for hash in hashes {
            if !found && bool::from(hash.as_bytes().ct_eq(typed.as_bytes())) {
                found = true;
            } else {
                kept.push(hash);
            }
        }
        if !found {
            return Ok(None);
        }
        let kept = serde_json::to_string(&kept).map_err(ApiError::internal)?;
        let used = self.db.with(|c| {
            c.execute(
                "UPDATE access_factors SET recovery = ?1 WHERE user_id = ?2 AND recovery = ?3",
                params![kept, user_id, left],
            )
        })?;
        Ok((used == 1).then_some(Proof::Recovery))
    }

    /// A device remembered for 30 days: its mark, given to it once. The person's oldest marks past `DEVICES_MAX` go.
    pub fn remember(&self, user_id: &str, token_version: u64, name: &str, now: u64) -> Result<String, ApiError> {
        let (id, secret) = (random_hex(8), random_hex(24));
        let name: String = name.chars().filter(|c| !c.is_control()).take(80).collect();
        self.db.transaction(|tx| {
            tx.execute(
                "INSERT INTO access_devices (id, user_id, hash, name, token_version, created_at, expires_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id,
                    user_id,
                    sha256_hex(&secret),
                    name.trim(),
                    token_version as i64,
                    now_iso(),
                    (now + DEVICE_MS) as i64
                ],
            )?;
            tx.execute(
                "DELETE FROM access_devices WHERE user_id = ?1 AND id NOT IN \
                 (SELECT id FROM access_devices WHERE user_id = ?1 ORDER BY expires_at DESC LIMIT ?2)",
                params![user_id, DEVICES_MAX as i64],
            )?;
            Ok(())
        })?;
        Ok(format!("{id}.{secret}"))
    }

    /// Whether a device's mark is the person's, not expired, and given since their last new password, «Выйти везде»
    /// or new role. A good one is noted as used.
    pub fn known_device(&self, user_id: &str, token_version: u64, mark: &str, now: u64) -> Result<bool, ApiError> {
        let Some((id, secret)) = mark.trim().split_once('.') else { return Ok(false) };
        if id.is_empty() || id.len() > 32 || secret.len() > 128 {
            return Ok(false);
        }
        let row: Option<(String, String, i64, i64)> = self.db.with(|c| {
            c.query_row(
                "SELECT user_id, hash, token_version, expires_at FROM access_devices WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()
        })?;
        let Some((owner, hash, version, expires)) = row else { return Ok(false) };
        let right = bool::from(hash.as_bytes().ct_eq(sha256_hex(secret).as_bytes()));
        if !right || owner != user_id || version as u64 != token_version || (expires as u64) < now {
            return Ok(false);
        }
        self.db
            .with(|c| c.execute("UPDATE access_devices SET last_used_at = ?1 WHERE id = ?2", params![now_iso(), id]))?;
        Ok(true)
    }

    /// The person's remembered devices, newest first; those whose marks ended are left out.
    pub fn devices(&self, user_id: &str, token_version: u64, now: u64) -> Result<Vec<DeviceView>, ApiError> {
        Ok(self.db.with(|c| {
            let mut rows = c.prepare(
                "SELECT id, name, created_at, last_used_at, expires_at FROM access_devices \
                 WHERE user_id = ?1 AND token_version = ?2 AND expires_at >= ?3 ORDER BY created_at DESC",
            )?;
            let devices = rows
                .query_map(params![user_id, token_version as i64, now as i64], |row| {
                    Ok(DeviceView {
                        id: row.get(0)?,
                        name: row.get(1)?,
                        created_at: row.get(2)?,
                        last_used_at: row.get(3)?,
                        expires_at: row.get::<_, i64>(4)? as u64,
                    })
                })?
                .collect::<rusqlite::Result<Vec<_>>>();
            devices
        })?)
    }

    /// One of the person's devices forgotten: it signs in with a code again. False when there is no such one.
    pub fn forget_device(&self, user_id: &str, id: &str) -> Result<bool, ApiError> {
        let gone = self
            .db
            .with(|c| c.execute("DELETE FROM access_devices WHERE id = ?1 AND user_id = ?2", params![id, user_id]))?;
        Ok(gone > 0)
    }

    /// The event log of the database the codes are in.
    pub fn course(&self) -> &crate::course::CourseLog {
        self.db.course()
    }

    fn forget_devices(&self, user_id: &str) -> Result<(), ApiError> {
        self.db.with(|c| c.execute("DELETE FROM access_devices WHERE user_id = ?1", params![user_id]))?;
        Ok(())
    }

    /// An `access.factor` event: whose codes, what changed, who changed them (`person-…`).
    fn event(&self, user_id: &str, change: &str, actor: &str) {
        let event = Event::new(NONE, kinds::ACCESS_FACTOR, actor, How::Said).data(json!({
            "user": user_id,
            "change": change,
        }));
        self.db.course().write(event);
    }
}

#[cfg(test)]
#[path = "factors_tests.rs"]
mod tests;
