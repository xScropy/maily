//! Encrypts secrets with Windows DPAPI, so only this Windows user can read them.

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
