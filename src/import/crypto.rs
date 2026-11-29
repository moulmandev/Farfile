//! How other clients keep their passwords, undone: Windows' own protection
//! (DPAPI), what Electron applications use on top of it, and the AES the
//! others use with keys of their own. Only ever decrypts.

use aws_lc_rs::cipher::{AES_128, AES_256, DecryptionContext, PaddedBlockDecryptingKey, UnboundCipherKey};

pub fn hex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
        .collect()
}

pub fn base64(text: &str) -> Option<Vec<u8>> {
    super::decode_base64(text)
}

/// AES-CBC with PKCS#7 padding: AES-128 or AES-256 by the length of the key.
pub fn aes_cbc(key: &[u8], iv: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let iv: [u8; 16] = iv.try_into().ok()?;
    let key = PaddedBlockDecryptingKey::cbc_pkcs7(aes_key(key)?).ok()?;
    let mut buffer = data.to_vec();
    let plain = key.decrypt(&mut buffer, DecryptionContext::Iv128(iv.into())).ok()?;
    Some(plain.to_vec())
}

/// AES-ECB with PKCS#7 padding (MySQL's login file).
pub fn aes_ecb(key: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    let key = PaddedBlockDecryptingKey::ecb_pkcs7(aes_key(key)?).ok()?;
    let mut buffer = data.to_vec();
    let plain = key.decrypt(&mut buffer, DecryptionContext::None).ok()?;
    Some(plain.to_vec())
}

fn aes_key(key: &[u8]) -> Option<UnboundCipherKey> {
    let algorithm = match key.len() {
        16 => &AES_128,
        32 => &AES_256,
        _ => return None,
    };
    UnboundCipherKey::new(algorithm, key).ok()
}

/// AES-256-GCM, the tag at the end of `sealed`, no associated data.
pub fn aes_gcm(key: &[u8], nonce: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::aead::Aead;
    use aes_gcm::{Aes256Gcm, KeyInit};

    let cipher = Aes256Gcm::new_from_slice(key).ok()?;
    let nonce = aes_gcm::aead::Nonce::<Aes256Gcm>::try_from(nonce).ok()?;
    cipher.decrypt(&nonce, sealed).ok()
}

/// What Windows protected for this user (`CryptProtectData`, no extra
/// entropy). `None` elsewhere, or when it was another user's.
#[cfg(windows)]
pub fn unprotect(blob: &[u8]) -> Option<Vec<u8>> {
    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData};

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(blob.len()).ok()?,
        pbData: blob.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: `input` points at `blob`, which outlives the call and is only
    // read; the optional arguments are null; `output` is written by the call.
    let done = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if done == 0 || output.pbData.is_null() {
        return None;
    }
    // SAFETY: on success `output` describes a buffer Windows allocated for
    // us, freed once copied.
    let plain = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
    unsafe { LocalFree(output.pbData.cast()) };
    Some(plain)
}

#[cfg(not(windows))]
pub fn unprotect(_blob: &[u8]) -> Option<Vec<u8>> {
    None
}

/// The key of Chromium's `v10` scheme on Linux when no keyring holds one:
/// PBKDF2-HMAC-SHA1 of "peanuts", salt "saltysalt", one round, 16 bytes.
const LINUX_V10_KEY: [u8; 16] = [
    0xfd, 0x62, 0x1f, 0xe5, 0xa2, 0xb4, 0x02, 0x53, 0x9d, 0xfa, 0x14, 0x7c, 0xa9, 0x27, 0x27, 0x78,
];

/// What an Electron application sealed with `safeStorage` (as MongoDB
/// Compass does), given its `Local State` file. Windows: `v10`, a 12-byte
/// nonce and AES-256-GCM under a key Windows protects. Linux without a
/// keyring: AES-128-CBC under a fixed key. macOS keeps the key in the
/// Keychain, which is not read: `None`.
pub fn electron(local_state: Option<&str>, blob: &[u8]) -> Option<Vec<u8>> {
    let Some(sealed) = blob.strip_prefix(b"v10") else {
        // Older versions on Windows: Windows' protection alone.
        return if cfg!(windows) { unprotect(blob) } else { None };
    };
    if cfg!(windows) {
        let state: serde_json::Value = serde_json::from_str(local_state?).ok()?;
        let key = base64(state["os_crypt"]["encrypted_key"].as_str()?)?;
        let key = unprotect(key.strip_prefix(b"DPAPI")?)?;
        let (nonce, sealed) = sealed.split_at_checked(12)?;
        return aes_gcm(&key, nonce, sealed);
    }
    if cfg!(target_os = "linux") {
        return aes_cbc(&LINUX_V10_KEY, &[b' '; 16], sealed);
    }
    None
}

/// What Node's `simple-encryptor` sealed under the text `key` (DbGate,
/// Beekeeper Studio): 64 hex digits of HMAC (not checked: a wrong key fails
/// AES or JSON anyway), 32 of IV, then base64 of AES-256-CBC under SHA-256
/// of the key, of JSON.
pub fn simple_encryptor(key: &str, token: &str) -> Option<serde_json::Value> {
    use sha2::{Digest, Sha256};

    let key: [u8; 32] = Sha256::digest(key.as_bytes()).into();
    let token = token.trim();
    let iv = hex(token.get(64..96)?)?;
    let sealed = base64(token.get(96..)?)?;
    serde_json::from_slice(&aes_cbc(&key, &iv, &sealed)?).ok()
}

/// Text as a password: UTF-8 without control characters, or nothing.
pub fn password(bytes: Vec<u8>) -> Option<String> {
    let text = String::from_utf8(bytes).ok()?;
    (!text.chars().any(char::is_control)).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aes_modes() {
        // Made with Python's `cryptography`: "secret" in each mode.
        let key = hex("000102030405060708090a0b0c0d0e0f").unwrap();
        let iv = hex("0f0e0d0c0b0a09080706050403020100").unwrap();
        let cbc = hex("3d1f1e4676b7dcca0a39bc6d35f36f9e").unwrap();
        assert_eq!(aes_cbc(&key, &iv, &cbc).as_deref(), Some(&b"secret"[..]));
        let ecb = hex("a39859bff58e30eb1323a4be1a71d952").unwrap();
        assert_eq!(aes_ecb(&key, &ecb).as_deref(), Some(&b"secret"[..]));
        assert!(aes_cbc(&key, &iv, &ecb).is_none_or(|plain| plain != b"secret"));
        assert!(aes_cbc(&key[..5], &iv, &cbc).is_none(), "not a key length of AES");
        assert_eq!(hex("0aFF"), Some(vec![10, 255]));
        assert!(hex("abc").is_none() && hex("zz").is_none());
    }

    #[test]
    fn electron_on_linux_without_a_keyring() {
        // "hunter2" sealed by Chromium's Linux `v10` scheme.
        let blob = [b"v10".as_slice(), &hex("58186cf88abd515a1cd36afe2d4d93ca").unwrap()].concat();
        let opened = electron(None, &blob);
        if cfg!(target_os = "linux") {
            assert_eq!(opened.as_deref(), Some(&b"hunter2"[..]));
        } else if cfg!(target_os = "macos") {
            assert!(opened.is_none());
        }
        assert_eq!(password(b"ok".to_vec()).as_deref(), Some("ok"));
        assert!(password(vec![0xff]).is_none() && password(b"a\x01".to_vec()).is_none());
    }

    #[cfg(windows)]
    #[test]
    fn windows_protection_round_trip() {
        use windows_sys::Win32::Foundation::LocalFree;
        use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptProtectData};

        let plain = b"protected for this user";
        let input = CRYPT_INTEGER_BLOB { cbData: plain.len() as u32, pbData: plain.as_ptr().cast_mut() };
        let mut output = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
        // SAFETY: as in `unprotect`.
        let done = unsafe {
            CryptProtectData(&input, std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null(), 0, &mut output)
        };
        assert_ne!(done, 0);
        let blob = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) }.to_vec();
        unsafe { LocalFree(output.pbData.cast()) };
        assert_eq!(unprotect(&blob).as_deref(), Some(&plain[..]));
        assert!(unprotect(b"not a blob").is_none());
    }
}
