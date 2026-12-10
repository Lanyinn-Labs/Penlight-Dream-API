use aes::cipher::{BlockDecryptMut, KeyIvInit};
use aes::Aes128;
use cbc::cipher::block_padding::NoPadding;
use cbc::Decryptor;
use thiserror::Error;

type Aes128CbcDec = Decryptor<Aes128>;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("payload length {0} is not a positive multiple of the AES block size (16)")]
    InvalidPayload(usize),
    #[error("AES-128-CBC decryption failed")]
    DecryptFailed,
}

/// Decrypts a Garupa API response body with AES-128-CBC and no padding.
///
/// The key and IV are the 16-byte values configured per server in
/// `GARUPA_ENCRYPTION_KEYS` and `GARUPA_ENCRYPTION_IVS`. Garupa payloads are
/// always a multiple of the block size, so no padding step is needed.
pub fn decrypt_aes_128_cbc(key: &[u8; 16], iv: &[u8; 16], payload: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if payload.is_empty() || !payload.len().is_multiple_of(16) {
        return Err(CryptoError::InvalidPayload(payload.len()));
    }

    let mut buf = payload.to_vec();
    let decipher = Aes128CbcDec::new(key.into(), iv.into());
    decipher
        .decrypt_padded_mut::<NoPadding>(&mut buf)
        .map_err(|_| CryptoError::DecryptFailed)?;
    Ok(buf)
}
