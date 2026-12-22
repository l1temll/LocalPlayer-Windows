//! Windows Credential Manager wrapper replacing iOS KeychainHelper.
//! Stores the 5 provider secrets securely under the current Windows user account.

pub const SECRET_YOUTUBE_COOKIE: &str = "youtube_cookie";
pub const SECRET_YOUTUBE_PO_TOKEN: &str = "youtube_po_token";
pub const SECRET_SPOTIFY_CLIENT_ID: &str = "spotify_client_id";
pub const SECRET_SPOTIFY_CLIENT_SECRET: &str = "spotify_client_secret";
pub const SECRET_SPOTIFY_SP_DC: &str = "spotify_sp_dc";

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn target_name(key: &str) -> Vec<u16> {
        let s = format!("lplay/{key}\0");
        s.encode_utf16().collect()
    }

    pub fn save_secret(key: &str, value: &str) -> Result<(), String> {
        if value.is_empty() {
            return delete_secret(key);
        }
        let mut target = target_name(key);
        let bytes = value.as_bytes();
        let cred = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: unsafe { std::mem::zeroed() },
            CredentialBlobSize: bytes.len() as u32,
            CredentialBlob: bytes.as_ptr() as *mut u8,
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: std::ptr::null_mut(),
        };
        let ok = unsafe { CredWriteW(&cred, 0) };
        if ok == 0 {
            Err(format!(
                "CredWriteW failed: {}",
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(())
        }
    }

    pub fn load_secret(key: &str) -> Option<String> {
        let target = target_name(key);
        let mut pcred: *mut CREDENTIALW = std::ptr::null_mut();
        let ok = unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut pcred) };
        if ok == 0 || pcred.is_null() {
            return None;
        }
        let value = unsafe {
            let cred = &*pcred;
            if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                None
            } else {
                let slice = std::slice::from_raw_parts(
                    cred.CredentialBlob,
                    cred.CredentialBlobSize as usize,
                );
                String::from_utf8(slice.to_vec()).ok()
            }
        };
        unsafe { CredFree(pcred as *const _) };
        value
    }

    pub fn delete_secret(key: &str) -> Result<(), String> {
        let target = target_name(key);
        let _ = unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) };
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    use parking_lot::Mutex;
    use std::collections::HashMap;

    static FALLBACK: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

    pub fn save_secret(key: &str, value: &str) -> Result<(), String> {
        let mut g = FALLBACK.lock();
        let map = g.get_or_insert_with(HashMap::new);
        if value.is_empty() {
            map.remove(key);
        } else {
            map.insert(key.to_string(), value.to_string());
        }
        Ok(())
    }

    pub fn load_secret(key: &str) -> Option<String> {
        FALLBACK.lock().as_ref()?.get(key).cloned()
    }

    pub fn delete_secret(key: &str) -> Result<(), String> {
        if let Some(m) = FALLBACK.lock().as_mut() {
            m.remove(key);
        }
        Ok(())
    }
}

pub use imp::{delete_secret, load_secret, save_secret};
