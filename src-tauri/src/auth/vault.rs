//! Encrypts secrets so that only this user of this computer can read them.
//!
//! Windows has this built in (DPAPI). On macOS and Linux a random key is kept in the
//! Keychain or the desktop's secret service, and secrets are encrypted with it.

pub use system::{open, seal};

#[cfg(windows)]
mod system {
    use crate::error::{Error, Result};
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB};

    pub fn seal(plain: &[u8]) -> Result<Vec<u8>> {
        run(plain, true)
    }

    pub fn open(sealed: &[u8]) -> Result<Vec<u8>> {
        run(sealed, false)
    }

    fn run(data: &[u8], protect: bool) -> Result<Vec<u8>> {
        let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr() as *mut u8 };
        let mut out = CRYPT_INTEGER_BLOB::default();
        // SAFETY: `input` points at `data` for the whole call and is only read. On success Windows
        // allocates `out`, which is copied and then released with LocalFree as the API requires.
        unsafe {
            if protect {
                CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            }
            .map_err(|_| Error::user("Windows couldn't unlock a saved secret. Enter it again in Settings."))?;
            let bytes = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(out.pbData.cast())));
            Ok(bytes)
        }
    }
}

#[cfg(not(windows))]
mod system {
    use crate::error::{Error, Result};
    use chacha20poly1305::aead::{Aead, KeyInit};
    use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
    use std::sync::Mutex;

    const NONCE: usize = 12;
    static KEY: Mutex<Option<[u8; 32]>> = Mutex::new(None);

    fn locked() -> Error {
        Error::user("Maily couldn't reach your keychain. Unlock it, then try again.")
    }

    /// Tests must not touch the real keychain.
    #[cfg(test)]
    fn load() -> Result<[u8; 32]> {
        Ok([7; 32])
    }

    #[cfg(not(test))]
    fn load() -> Result<[u8; 32]> {
        let entry = keyring::Entry::new("app.maily.desktop", "secrets").map_err(|_| locked())?;
        match entry.get_secret() {
            Ok(k) => k.try_into().map_err(|_| locked()),
            // Only a missing key is replaced. A locked keychain must not cost the saved sign-ins.
            Err(keyring::Error::NoEntry) => {
                let mut k = [0u8; 32];
                getrandom::fill(&mut k).map_err(|_| locked())?;
                entry.set_secret(&k).map_err(|_| locked())?;
                Ok(k)
            }
            Err(_) => Err(locked()),
        }
    }

    fn cipher() -> Result<ChaCha20Poly1305> {
        let mut key = KEY.lock().unwrap_or_else(|e| e.into_inner());
        if key.is_none() {
            *key = Some(load()?);
        }
        Ok(ChaCha20Poly1305::new(Key::from_slice(&key.ok_or_else(locked)?)))
    }

    pub fn seal(plain: &[u8]) -> Result<Vec<u8>> {
        let mut out = vec![0u8; NONCE];
        getrandom::fill(&mut out).map_err(|_| locked())?;
        let sealed = cipher()?.encrypt(Nonce::from_slice(&out), plain).map_err(|_| locked())?;
        out.extend(sealed);
        Ok(out)
    }

    pub fn open(sealed: &[u8]) -> Result<Vec<u8>> {
        let (nonce, data) = sealed.split_at_checked(NONCE).ok_or_else(locked)?;
        cipher()?.decrypt(Nonce::from_slice(nonce), data).map_err(|_| Error::user("A saved secret couldn't be unlocked. Enter it again in Settings."))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip_hides_the_secret() {
        let sealed = super::seal(b"refresh-token").unwrap();
        assert!(!sealed.windows(7).any(|w| w == b"refresh"));
        assert_eq!(super::open(&sealed).unwrap(), b"refresh-token");
        assert!(super::open(b"garbage").is_err());
    }
}
