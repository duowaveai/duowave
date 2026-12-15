//! The codes of the sign-in from outside (docs/plans/self-host-stage3.md, 2.5): TOTP of RFC 6238 as every
//! authenticator app makes them — HMAC-SHA-1, 6 digits, a step of 30 s, one step either way taken. A code is taken at
//! a step after the last one used, so the same code is never taken twice.

use hmac::{Hmac, KeyInit, Mac};
use sha1::Sha1;
use subtle::ConstantTimeEq;

/// The secret's bytes (RFC 4226 asks for 160 bits).
pub const SECRET_BYTES: usize = 20;
const STEP_MS: u64 = 30_000;
const DIGITS: u32 = 6;

/// The step of a moment, ms since the epoch.
pub fn step_of(now_ms: u64) -> u64 {
    now_ms / STEP_MS
}

/// The code at a step (RFC 4226, 5.3), as six digits.
pub fn code_at(secret: &[u8], step: u64) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(secret).expect("HMAC takes a key of any size");
    mac.update(&step.to_be_bytes());
    let hash = mac.finalize().into_bytes();
    let offset = usize::from(hash[hash.len() - 1] & 0x0f);
    let number = u32::from_be_bytes([hash[offset] & 0x7f, hash[offset + 1], hash[offset + 2], hash[offset + 3]]);
    format!("{:0width$}", number % 10u32.pow(DIGITS), width = DIGITS as usize)
}

/// The step a code is right at, now or one step either way, and after `last` (a code taken once is not taken again).
/// Spaces and dashes in what was typed are left out.
pub fn check(secret: &[u8], typed: &str, now_ms: u64, last: u64) -> Option<u64> {
    let typed: String = typed.chars().filter(|c| !c.is_whitespace() && *c != '-').collect();
    if typed.len() != DIGITS as usize || !typed.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let now = step_of(now_ms);
    let mut found = None;
    // All three are counted, whichever matches: the time the check takes does not say which.
    for step in [now.saturating_sub(1), now, now + 1] {
        let right = bool::from(code_at(secret, step).as_bytes().ct_eq(typed.as_bytes()));
        if right && step > last && found.is_none() {
            found = Some(step);
        }
    }
    found
}

/// Base32 of RFC 4648 without padding: how an authenticator app takes the secret.
pub fn base32(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let mut out = String::with_capacity(bytes.len().div_ceil(5) * 8);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &byte in bytes {
        buffer = (buffer << 8) | u32::from(byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        out.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
    }
    out
}

/// What the panel's QR holds (panel/src/ui/qr.ts: byte mode, level M, up to version 10).
const ADDRESS_LONGEST: usize = 213;

/// The `otpauth://` address of the QR the panel shows: the home and the person as the app lists them. SHA-1, six digits
/// and 30 s are what every app takes when the address says nothing, so it does not; names too long for the QR are cut,
/// the longer one first.
pub fn otpauth(home: &str, person: &str, secret: &[u8]) -> String {
    let (mut home, mut person): (Vec<char>, Vec<char>) =
        (home.trim().chars().collect(), person.trim().chars().collect());
    loop {
        let (named, who) = (home.iter().collect::<String>(), person.iter().collect::<String>());
        let address =
            format!("otpauth://totp/{}:{}?secret={}&issuer=DuoWave", encode(&named), encode(&who), base32(secret));
        if address.len() <= ADDRESS_LONGEST || (home.len() <= 1 && person.len() <= 1) {
            return address;
        }
        if home.len() >= person.len() {
            home.pop();
        } else {
            person.pop();
        }
    }
}

/// Percent-encoding of everything but the unreserved characters of RFC 3986.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.trim().bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// The secret back from what a person types into their app: what the tests' «app» does.
#[cfg(test)]
pub(crate) fn from_base32(text: &str) -> Vec<u8> {
    const ALPHABET: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let (mut out, mut buffer, mut bits) = (Vec::new(), 0u32, 0u32);
    for letter in text.chars() {
        buffer = (buffer << 5) | ALPHABET.find(letter).expect("a base32 letter") as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 6238, appendix B, SHA-1: the last six of the eight digits.
    #[test]
    fn makes_the_codes_of_the_rfc() {
        let secret = b"12345678901234567890";
        for (seconds, code) in [
            (59u64, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
            (20_000_000_000, "353130"),
        ] {
            assert_eq!(code_at(secret, step_of(seconds * 1000)), code, "at {seconds}");
        }
    }

    #[test]
    fn takes_a_step_either_way_and_never_the_same_step_twice() {
        let secret = b"12345678901234567890";
        let now = 1_111_111_111_000;
        let step = step_of(now);
        assert_eq!(check(secret, "050471", now, 0), Some(step));
        assert_eq!(check(secret, "050 471", now, 0), Some(step), "spaces are left out");
        assert_eq!(check(secret, &code_at(secret, step - 1), now, 0), Some(step - 1));
        assert_eq!(check(secret, &code_at(secret, step + 1), now, 0), Some(step + 1));
        assert_eq!(check(secret, &code_at(secret, step + 2), now, 0), None, "two steps ahead");
        assert_eq!(check(secret, "050471", now, step), None, "taken once");
        assert_eq!(check(secret, "05047", now, 0), None);
        assert_eq!(check(secret, "05047a", now, 0), None);
    }

    #[test]
    fn writes_the_secret_and_the_address_as_authenticator_apps_read_them() {
        assert_eq!(base32(b"12345678901234567890"), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        assert_eq!(base32(b"f"), "MY");
        assert_eq!(base32(b"foobar"), "MZXW6YTBOI");
        assert_eq!(
            otpauth("Дом", "Аня Иванова", b"12345678901234567890"),
            "otpauth://totp/%D0%94%D0%BE%D0%BC:%D0%90%D0%BD%D1%8F%20%D0%98%D0%B2%D0%B0%D0%BD%D0%BE%D0%B2%D0%B0\
             ?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=DuoWave"
        );
        // Long names are cut to fit the panel's QR, the longer one first.
        let long = otpauth(&"Дача".repeat(10), "Анна-Мария Иванова-Петрова", b"12345678901234567890");
        assert!(long.len() <= ADDRESS_LONGEST, "{}", long.len());
        let label = long.trim_start_matches("otpauth://totp/").split('?').next().unwrap();
        let (home, person) = label.split_once(':').unwrap();
        assert!(home.len() > 6 && person.len() > 6, "both keep a part: {label}");
    }
}
