use tauri::Url;

pub struct SavedCredential {
    pub username: String,
    pub password: String,
}

fn target_name(tab_id: &str) -> String {
    format!("IdleDeck:tab:{}", tab_id)
}

pub fn hosts_match(expected_url: &str, current_url: &str) -> bool {
    let Ok(expected) = Url::parse(expected_url.trim()) else {
        return false;
    };
    let Ok(current) = Url::parse(current_url.trim()) else {
        return false;
    };
    if !matches!(expected.scheme(), "http" | "https")
        || !matches!(current.scheme(), "http" | "https")
    {
        return false;
    }
    let (Some(exp_host), Some(cur_host)) = (expected.host_str(), current.host_str()) else {
        return false;
    };
    exp_host.eq_ignore_ascii_case(cur_host)
        && expected.port_or_known_default() == current.port_or_known_default()
}

#[cfg(target_os = "windows")]
mod platform {
    use super::{target_name, SavedCredential};
    use std::ffi::c_void;
    use std::slice;
    use windows::core::{HSTRING, PWSTR};
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    const MAX_CRED_BLOB_BYTES: usize = 2560;

    fn to_wide_null(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn save_credential(tab_id: &str, username: &str, password: &str) -> Result<(), String> {
        let user = username.trim();
        if user.is_empty() {
            return Err("Informe o usuário/e-mail".to_string());
        }
        if password.is_empty() {
            return Err("Informe a senha".to_string());
        }

        let mut blob = password.as_bytes().to_vec();
        if blob.len() > MAX_CRED_BLOB_BYTES {
            blob.fill(0);
            return Err("Senha excede o limite do Cofre do Windows (2560 bytes)".to_string());
        }

        let mut target_w = to_wide_null(&target_name(tab_id));
        let mut user_w = to_wide_null(user);

        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target_w.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            UserName: PWSTR(user_w.as_mut_ptr()),
            ..Default::default()
        };

        let result = unsafe { CredWriteW(&cred, 0) }
            .map_err(|e| format!("Erro ao salvar no Cofre do Windows: {}", e));

        blob.fill(0);
        result
    }

    pub fn read_credential(tab_id: &str) -> Result<Option<SavedCredential>, String> {
        let target = HSTRING::from(target_name(tab_id));
        let mut cred_ptr: *mut CREDENTIALW = std::ptr::null_mut();

        unsafe {
            if CredReadW(&target, CRED_TYPE_GENERIC, 0, &mut cred_ptr).is_err()
                || cred_ptr.is_null()
            {
                return Ok(None);
            }

            let cred = &*cred_ptr;
            let username = if cred.UserName.is_null() {
                String::new()
            } else {
                cred.UserName.to_string().unwrap_or_default()
            };

            let password = if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
                String::new()
            } else {
                let bytes =
                    slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
                String::from_utf8_lossy(bytes).into_owned()
            };

            CredFree(cred_ptr as *const c_void);

            if username.is_empty() && password.is_empty() {
                Ok(None)
            } else {
                Ok(Some(SavedCredential { username, password }))
            }
        }
    }

    pub fn has_credential(tab_id: &str) -> Option<String> {
        read_credential(tab_id).ok().flatten().map(|mut c| {
            c.password.clear();
            c.username
        })
    }

    pub fn delete_credential(tab_id: &str) -> Result<(), String> {
        let target = HSTRING::from(target_name(tab_id));
        unsafe {
            let _ = CredDeleteW(&target, CRED_TYPE_GENERIC, 0);
        }
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::SavedCredential;

    pub fn save_credential(_tab_id: &str, _username: &str, _password: &str) -> Result<(), String> {
        Err("Cofre do Windows disponível apenas no Windows".to_string())
    }

    pub fn read_credential(_tab_id: &str) -> Result<Option<SavedCredential>, String> {
        Ok(None)
    }

    pub fn has_credential(_tab_id: &str) -> Option<String> {
        None
    }

    pub fn delete_credential(_tab_id: &str) -> Result<(), String> {
        Ok(())
    }
}

pub fn save_credential(tab_id: &str, username: &str, password: &str) -> Result<(), String> {
    platform::save_credential(tab_id, username, password)
}

pub fn read_credential(tab_id: &str) -> Result<Option<SavedCredential>, String> {
    platform::read_credential(tab_id)
}

pub fn has_credential(tab_id: &str) -> Option<String> {
    platform::has_credential(tab_id)
}

pub fn delete_credential(tab_id: &str) -> Result<(), String> {
    platform::delete_credential(tab_id)
}

#[cfg(test)]
mod tests {
    use super::hosts_match;

    #[test]
    fn matches_same_host_across_paths_and_case() {
        assert!(hosts_match(
            "https://game.example.com/play",
            "https://GAME.EXAMPLE.COM/login?next=1"
        ));
        assert!(hosts_match("http://example.com", "http://example.com/auth"));
    }

    #[test]
    fn rejects_different_host_subdomain_port_or_scheme() {
        assert!(!hosts_match(
            "https://example.com",
            "http://example.com/auth"
        ));
        assert!(!hosts_match(
            "https://game.example.com",
            "https://evil.example.com/login"
        ));
        assert!(!hosts_match(
            "https://game.example.com",
            "https://other.com/login"
        ));
        assert!(!hosts_match(
            "https://game.example.com:8443",
            "https://game.example.com/login"
        ));
        assert!(!hosts_match("https://game.example.com", "about:blank"));
    }
}
