//! The panel's session tokens: stateless, HMAC-signed with the secret only the gateway's sealed store holds. The
//! payload is the person, their token version, the expiry, when they signed in and where: bumping the version (a new
//! password, «выйти везде», a new role) ends every session at once. A token given after the codes is the outside
//! scope (`o`, docs/plans/self-host-stage3.md, 2.6): only such a token counts from outside the home.
//! `v3.<user>.<version>.<expiry>.<since>.<scope>.<signature>`, the signature base64url. A `v2` token of before
//! (`v2.<user>.<version>.<expiry>.<signature>`) reads as the home scope.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use subtle::ConstantTimeEq;

/// Where a token counts: at home only, or from outside too (given after the codes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Home,
    Outside,
}

impl Scope {
    fn tag(self) -> &'static str {
        match self {
            Scope::Home => "h",
            Scope::Outside => "o",
        }
    }

    fn of(tag: &str) -> Option<Scope> {
        match tag {
            "h" => Some(Scope::Home),
            "o" => Some(Scope::Outside),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenClaims {
    pub user_id: String,
    pub version: u64,
    /// Milliseconds since the epoch.
    pub expires_at: u64,
    /// When the person signed in, ms since the epoch: a renewed token keeps it.
    pub since: u64,
    pub scope: Scope,
}

fn sign(payload: &str, secret: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC takes a key of any size");
    mac.update(payload.as_bytes());
    URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

fn digits(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

pub fn issue_token(claims: &TokenClaims, secret: &str) -> String {
    let payload = format!(
        "v3.{}.{}.{}.{}.{}",
        claims.user_id,
        claims.version,
        claims.expires_at,
        claims.since,
        claims.scope.tag()
    );
    let signature = sign(&payload, secret);
    format!("{payload}.{signature}")
}

/// The claims of a token this secret signed and that has not expired; None otherwise. A `v2` token is the home
/// scope, signed in a month before its expiry.
pub fn read_token(token: &str, secret: &str, now: u64) -> Option<TokenClaims> {
    let parts: Vec<&str> = token.split('.').collect();
    let claims = match parts[..] {
        ["v3", user_id, version, expiry, since, scope, signature] if !user_id.is_empty() => {
            let payload = format!("v3.{user_id}.{version}.{expiry}.{since}.{scope}");
            if !same(signature, &sign(&payload, secret)) {
                return None;
            }
            TokenClaims {
                user_id: user_id.to_string(),
                version: digits(version)?,
                expires_at: digits(expiry)?,
                since: digits(since)?,
                scope: Scope::of(scope)?,
            }
        }
        ["v2", user_id, version, expiry, signature] if !user_id.is_empty() => {
            if !same(signature, &sign(&format!("v2.{user_id}.{version}.{expiry}"), secret)) {
                return None;
            }
            let expires_at = digits(expiry)?;
            TokenClaims {
                user_id: user_id.to_string(),
                version: digits(version)?,
                expires_at,
                since: expires_at.saturating_sub(30 * 86_400_000),
                scope: Scope::Home,
            }
        }
        _ => return None,
    };
    if claims.expires_at < now {
        return None;
    }
    Some(claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn claims(scope: Scope) -> TokenClaims {
        TokenClaims { user_id: "7c1f".into(), version: 3, expires_at: 2_000_000, since: 1_500_000, scope }
    }

    #[test]
    fn reads_back_what_it_issued_until_it_expires() {
        for scope in [Scope::Home, Scope::Outside] {
            let token = issue_token(&claims(scope), SECRET);
            assert!(token.starts_with(&format!("v3.7c1f.3.2000000.1500000.{}.", scope.tag())), "{token}");
            assert!(!token.contains('='), "base64url without padding");
            assert_eq!(read_token(&token, SECRET, 1_000_000), Some(claims(scope)));
            assert_eq!(read_token(&token, SECRET, 2_000_000), Some(claims(scope)), "valid up to its expiry");
            assert_eq!(read_token(&token, SECRET, 2_000_001), None);
        }
    }

    #[test]
    fn a_token_of_before_reads_as_the_home_scope() {
        let payload = "v2.7c1f.3.2592100000";
        let token = format!("{payload}.{}", sign(payload, SECRET));
        let claims = read_token(&token, SECRET, 0).unwrap();
        assert_eq!((claims.scope, claims.since, claims.version), (Scope::Home, 100_000, 3));
        assert_eq!(read_token(&token.replace(".3.", ".4."), SECRET, 0), None);
    }

    #[test]
    fn refuses_another_secret_a_changed_payload_and_other_formats() {
        let token = issue_token(&claims(Scope::Home), SECRET);
        assert_eq!(read_token(&token, &SECRET.replace('0', "1"), 0), None);
        assert_eq!(read_token(&token.replace(".3.", ".4."), SECRET, 0), None);
        assert_eq!(read_token(&token.replace(".h.", ".o."), SECRET, 0), None, "the scope is signed");
        assert_eq!(read_token(&token.replace("v3.", "v4."), SECRET, 0), None);
        // The first panel's `<expiry>.<id>.<signature>` is not read: the Rust gateway starts its own database.
        let legacy = format!("2000000.7c1f.{}", sign("2000000.7c1f", SECRET));
        assert_eq!(read_token(&legacy, SECRET, 0), None);
        let unsigned = format!("v2.7c1f.x.2000000.{}", sign("v2.7c1f.x.2000000", SECRET));
        assert_eq!(read_token(&unsigned, SECRET, 0), None, "the version is a number");
        let scoped = format!("v3.7c1f.3.2000000.1.x.{}", sign("v3.7c1f.3.2000000.1.x", SECRET));
        assert_eq!(read_token(&scoped, SECRET, 0), None, "a scope it does not know");
        assert_eq!(read_token("", SECRET, 0), None);
    }
}
