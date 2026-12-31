//! WebDAV 端到端独立密码加密信封：`HSPDAV01` + 16 字节随机盐 + 12 字节随机 nonce + ChaCha20-Poly1305 密文。
//! 密钥由用户独立的「同步密码」经 PBKDF2-HMAC-SHA256（200,000 次迭代）派生。

use std::num::NonZeroU32;

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, Nonce, UnboundKey};
use ring::pbkdf2::{self, PBKDF2_HMAC_SHA256};
use ring::rand::{SecureRandom, SystemRandom};

use super::WebdavError;

pub const MAGIC: &[u8; 8] = b"HSPDAV01";
const SALT_LEN: usize = 16;
const NONCE_LEN: usize = 12;
const KEY_LEN: usize = 32;
const ITERATIONS: u32 = 200_000;

fn derive_key(password: &str, salt: &[u8; SALT_LEN]) -> LessSafeKey {
    let mut raw = [0u8; KEY_LEN];
    pbkdf2::derive(
        PBKDF2_HMAC_SHA256,
        NonZeroU32::new(ITERATIONS).expect("non-zero iterations"),
        salt,
        password.as_bytes(),
        &mut raw,
    );
    let unbound = UnboundKey::new(&CHACHA20_POLY1305, &raw).expect("valid ChaCha20-Poly1305 key");
    LessSafeKey::new(unbound)
}

/// 加密一段明文，输出 `MAGIC || salt || nonce || ciphertext+tag`。
pub fn encrypt(plaintext: &[u8], password: &str) -> Result<Vec<u8>, WebdavError> {
    if password.is_empty() {
        return Err(WebdavError::MissingSyncPassword);
    }
    let rng = SystemRandom::new();
    let mut salt = [0u8; SALT_LEN];
    let mut nonce_bytes = [0u8; NONCE_LEN];
    rng.fill(&mut salt)
        .map_err(|_| WebdavError::Crypto("random salt generation failed".to_owned()))?;
    rng.fill(&mut nonce_bytes)
        .map_err(|_| WebdavError::Crypto("random nonce generation failed".to_owned()))?;

    let key = derive_key(password, &salt);
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    let mut in_out = plaintext.to_vec();
    key.seal_in_place_append_tag(nonce, Aad::from(MAGIC.as_slice()), &mut in_out)
        .map_err(|_| WebdavError::Crypto("encryption failed".to_owned()))?;

    let mut out = Vec::with_capacity(MAGIC.len() + SALT_LEN + NONCE_LEN + in_out.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&in_out);
    Ok(out)
}

/// 解密信封并校验 magic 与 Poly1305 认证标签。
pub fn decrypt(blob: &[u8], password: &str) -> Result<Vec<u8>, WebdavError> {
    if password.is_empty() {
        return Err(WebdavError::MissingSyncPassword);
    }
    let header_len = MAGIC.len() + SALT_LEN + NONCE_LEN;
    if blob.len() < header_len + CHACHA20_POLY1305.tag_len() {
        return Err(WebdavError::Crypto(
            "encrypted payload truncated".to_owned(),
        ));
    }
    if &blob[..MAGIC.len()] != MAGIC {
        return Err(WebdavError::Crypto("invalid envelope header".to_owned()));
    }
    let salt: [u8; SALT_LEN] = blob[MAGIC.len()..MAGIC.len() + SALT_LEN]
        .try_into()
        .expect("salt slice length");
    let nonce_bytes: [u8; NONCE_LEN] = blob[MAGIC.len() + SALT_LEN..header_len]
        .try_into()
        .expect("nonce slice length");
    let key = derive_key(password, &salt);
    let nonce = Nonce::assume_unique_for_key(nonce_bytes);
    let mut in_out = blob[header_len..].to_vec();
    let plain = key
        .open_in_place(nonce, Aad::from(MAGIC.as_slice()), &mut in_out)
        .map_err(|_| WebdavError::WrongPasswordOrCorrupt)?;
    Ok(plain.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_rejects_wrong_password() {
        let data = b"hspinput-webdav-secret-payload";
        let enc = encrypt(data, "strong-passphrase").unwrap();
        assert_ne!(&enc[..], data);
        assert_eq!(decrypt(&enc, "strong-passphrase").unwrap(), data);
        assert!(matches!(
            decrypt(&enc, "wrong-password"),
            Err(WebdavError::WrongPasswordOrCorrupt)
        ));
    }
}
