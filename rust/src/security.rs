//! Security utilities using Windows DPAPI (`CryptProtectData` / `CryptUnprotectData`).
//! 100% compatible with the Python implementation's encrypted 2FA blobs.

use std::ptr;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB,
};

fn to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Encrypt a UTF-8 string using Windows DPAPI tied to the current Windows user account.
pub fn encrypt_string(plaintext: &str, description: &str) -> Result<Vec<u8>, String> {
    if plaintext.is_empty() {
        return Ok(Vec::new());
    }

    let raw = plaintext.as_bytes();
    let input_blob = CRYPT_INTEGER_BLOB {
        cbData: raw.len() as u32,
        pbData: raw.as_ptr() as *mut u8,
    };
    let mut output_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };
    let desc_wide = to_wide_null(description);

    let ok = unsafe {
        CryptProtectData(
            &input_blob,
            desc_wide.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null(),
            0,
            &mut output_blob,
        )
    };

    if ok == 0 || output_blob.pbData.is_null() {
        return Err("DPAPI CryptProtectData failed".to_string());
    }

    let out = unsafe {
        let slice = std::slice::from_raw_parts(output_blob.pbData, output_blob.cbData as usize);
        let vec = slice.to_vec();
        LocalFree(output_blob.pbData as _);
        vec
    };

    Ok(out)
}

/// Decrypt bytes encrypted by `encrypt_string` (or Python's `win32crypt.CryptProtectData`).
pub fn decrypt_string(ciphertext: &[u8]) -> Result<String, String> {
    if ciphertext.is_empty() {
        return Ok(String::new());
    }
    if ciphertext.starts_with(b"FALLBACK:") {
        return Err("Legacy Python Fernet fallback blob cannot be decrypted without key".to_string());
    }

    let input_blob = CRYPT_INTEGER_BLOB {
        cbData: ciphertext.len() as u32,
        pbData: ciphertext.as_ptr() as *mut u8,
    };
    let mut output_blob = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: ptr::null_mut(),
    };

    let ok = unsafe {
        CryptUnprotectData(
            &input_blob,
            ptr::null_mut(),
            ptr::null(),
            ptr::null_mut(),
            ptr::null(),
            0,
            &mut output_blob,
        )
    };

    if ok == 0 || output_blob.pbData.is_null() {
        return Err("DPAPI CryptUnprotectData failed".to_string());
    }

    let out = unsafe {
        let slice = std::slice::from_raw_parts(output_blob.pbData, output_blob.cbData as usize);
        let s = String::from_utf8(slice.to_vec()).map_err(|e| e.to_string());
        LocalFree(output_blob.pbData as _);
        s
    }?;

    Ok(out)
}
