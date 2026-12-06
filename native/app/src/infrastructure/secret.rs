//! Penyimpanan kunci API.
//!
//! Di Windows kunci dienkripsi dengan DPAPI — hanya akun pengguna yang sama
//! di mesin yang sama yang bisa membukanya. Kunci tidak pernah masuk ke
//! `settings.json` dan tidak pernah ikut tersalin kalau folder data disalin
//! ke komputer lain.

use std::path::{Path, PathBuf};

fn secret_path_in(dir: &Path) -> PathBuf {
    dir.join("secret.bin")
}

#[cfg(windows)]
pub(crate) fn save_in(dir: &Path, value: &str) -> Result<(), String> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let path = secret_path_in(dir);
    if value.is_empty() {
        return match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }

    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    unsafe {
        let mut input = value.as_bytes().to_vec();
        let blob_in = CRYPT_INTEGER_BLOB {
            cbData: input.len() as u32,
            pbData: input.as_mut_ptr(),
        };
        let mut blob_out = CRYPT_INTEGER_BLOB::default();

        CryptProtectData(
            &blob_in,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut blob_out,
        )
        .map_err(|e| e.to_string())?;

        std::ptr::write_bytes(input.as_mut_ptr(), 0, input.len());

        let bytes = if !blob_out.pbData.is_null() && blob_out.cbData > 0 {
            let v = std::slice::from_raw_parts(blob_out.pbData, blob_out.cbData as usize).to_vec();
            let _ = LocalFree(HLOCAL(blob_out.pbData as *mut _));
            v
        } else {
            if !blob_out.pbData.is_null() {
                let _ = LocalFree(HLOCAL(blob_out.pbData as *mut _));
            }
            return Err("DPAPI returned empty cipher blob".to_string());
        };
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[cfg(windows)]
pub fn save(value: &str) -> Result<(), String> {
    save_in(&crate::infrastructure::store::data_dir(), value)
}

#[cfg(windows)]
pub fn load() -> String {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };

    let path = secret_path_in(&crate::infrastructure::store::data_dir());
    let Ok(mut raw) = std::fs::read(path) else {
        return String::new();
    };
    if raw.is_empty() {
        return String::new();
    }

    unsafe {
        let blob_in = CRYPT_INTEGER_BLOB {
            cbData: raw.len() as u32,
            pbData: raw.as_mut_ptr(),
        };
        let mut blob_out = CRYPT_INTEGER_BLOB::default();

        if CryptUnprotectData(
            &blob_in,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut blob_out,
        )
        .is_err()
        {
            return String::new();
        }

        if blob_out.pbData.is_null() || blob_out.cbData == 0 {
            if !blob_out.pbData.is_null() {
                let _ = LocalFree(HLOCAL(blob_out.pbData as *mut _));
            }
            return String::new();
        }

        let len = blob_out.cbData as usize;
        let bytes = std::slice::from_raw_parts(blob_out.pbData, len).to_vec();
        std::ptr::write_bytes(blob_out.pbData, 0, len);
        let _ = LocalFree(HLOCAL(blob_out.pbData as *mut _));
        String::from_utf8(bytes).unwrap_or_default()
    }
}

#[cfg(not(windows))]
pub(crate) fn save_in(dir: &Path, value: &str) -> Result<(), String> {
    let path = secret_path_in(dir);
    if value.is_empty() {
        return match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, value.as_bytes()).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[cfg(not(windows))]
pub fn save(value: &str) -> Result<(), String> {
    save_in(&crate::infrastructure::store::data_dir(), value)
}

#[cfg(not(windows))]
pub fn load() -> String {
    let path = secret_path_in(&crate::infrastructure::store::data_dir());
    std::fs::read_to_string(path).unwrap_or_default()
}
