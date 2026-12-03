//! Session tokens in the Windows Credential Manager.
//!
//! `accounts.json` keeps only what the interface needs to show an account. The
//! access, refresh and client tokens are written to the credential store, which
//! is protected by the user's Windows profile, and are read back when the store
//! loads. A failed write is reported and the token stays in `accounts.json`, so
//! an account is never lost because the store refused it.
//!
//! On a non-Windows host there is no such store: [`store`] fails, which keeps
//! the token in the JSON file and is the honest behaviour for a placeholder
//! build that only exists to let `cargo test` run.

use crate::error::{AppError, Result};

/// Target names are unique per account and per kind of token. Only letters,
/// digits, `-` and `_` survive, so a name can never be mistaken for a path.
pub fn target(account_id: &str, kind: &str) -> String {
    format!("NOCTURNE/{}/{}", segment(account_id), segment(kind))
}

fn segment(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "unknown".to_string()
    } else {
        cleaned
    }
}

#[cfg(windows)]
mod store {
    use super::{target, AppError, Result};
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    const SERVICE: &str = "app.nocturne.launcher";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn store(account_id: &str, kind: &str, secret: &str) -> Result<()> {
        let mut target_wide = wide(&target(account_id, kind));
        let mut user_wide = wide(SERVICE);
        let mut blob = secret.as_bytes().to_vec();
        let credential = CREDENTIALW {
            Flags: 0,
            Type: CRED_TYPE_GENERIC,
            TargetName: target_wide.as_mut_ptr(),
            Comment: std::ptr::null_mut(),
            LastWritten: FILETIME {
                dwLowDateTime: 0,
                dwHighDateTime: 0,
            },
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            AttributeCount: 0,
            Attributes: std::ptr::null_mut(),
            TargetAlias: std::ptr::null_mut(),
            UserName: user_wide.as_mut_ptr(),
        };
        // Windows copies the buffers, so they may be released right after.
        let written = unsafe { CredWriteW(&credential, 0) };
        if written == 0 {
            return Err(AppError::msg(
                "Windows Credential Manager refused to store the session token",
            ));
        }
        Ok(())
    }

    pub fn load(account_id: &str, kind: &str) -> Option<String> {
        let target_wide = wide(&target(account_id, kind));
        let mut raw: *mut CREDENTIALW = std::ptr::null_mut();
        let read = unsafe { CredReadW(target_wide.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) };
        if read == 0 || raw.is_null() {
            return None;
        }
        let credential = unsafe { &*raw };
        let bytes = if credential.CredentialBlob.is_null() || credential.CredentialBlobSize == 0 {
            Vec::new()
        } else {
            unsafe {
                std::slice::from_raw_parts(
                    credential.CredentialBlob,
                    credential.CredentialBlobSize as usize,
                )
            }
            .to_vec()
        };
        // The cast target is inferred from CredFree's own signature, which
        // differs between windows-sys versions.
        unsafe { CredFree(raw as _) };
        String::from_utf8(bytes).ok().filter(|text| !text.is_empty())
    }

    fn delete(account_id: &str, kind: &str) {
        let target_wide = wide(&target(account_id, kind));
        unsafe { CredDeleteW(target_wide.as_ptr(), CRED_TYPE_GENERIC, 0) };
    }

    pub fn delete_account(account_id: &str) {
        for kind in ["access", "refresh", "client"] {
            delete(account_id, kind);
        }
    }
}

#[cfg(not(windows))]
mod store {
    use super::{AppError, Result};

    pub fn store(_account_id: &str, _kind: &str, _secret: &str) -> Result<()> {
        Err(AppError::msg(
            "The Windows Credential Manager is only available in the Windows build",
        ))
    }

    pub fn load(_account_id: &str, _kind: &str) -> Option<String> {
        None
    }

    pub fn delete_account(_account_id: &str) {}
}

pub use store::{delete_account, load, store};

#[cfg(test)]
mod tests {
    use super::target;

    #[test]
    fn target_names_are_unique_per_account_and_kind() {
        let access = target("0f0d4b7e-1c3a-4c8d-9f11-223344556677", "access");
        let refresh = target("0f0d4b7e-1c3a-4c8d-9f11-223344556677", "refresh");
        assert_ne!(access, refresh);
        // NOCTURNE/<account>/<kind> has exactly two separators.
        assert!(access.starts_with("NOCTURNE/"));
        assert_eq!(access.matches('/').count(), 2);
        assert!(!access.contains('\\'));
    }

    #[test]
    fn target_names_cannot_escape_the_store_namespace() {
        let escaped = target("../../other", "access");
        assert!(escaped.starts_with("NOCTURNE/"));
        assert_eq!(escaped.matches('/').count(), 2);
        assert!(!escaped.contains(".."));
        assert!(!escaped.contains('\\'));
    }
}
