//! A secret that is kept for the user: Windows encrypts it, so that only this user on this computer can read it.
use crate::util::data_dir;
use std::path::PathBuf;
use windows::core::w;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

fn at(name: &str) -> PathBuf {
    data_dir().join(format!("{name}.secret"))
}
fn turned(b: &[u8], f: impl FnOnce(&CRYPT_INTEGER_BLOB, &mut CRYPT_INTEGER_BLOB) -> windows::core::Result<()>) -> Option<Vec<u8>> {
    let from = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as _ };
    let mut to = CRYPT_INTEGER_BLOB::default();
    f(&from, &mut to).ok()?;
    unsafe {
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(to.pbData as _)));
        Some(out)
    }
}
pub fn keep(name: &str, secret: &str) -> bool {
    let b = turned(secret.as_bytes(), |i, o| unsafe { CryptProtectData(i, w!("Drift"), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, o) });
    b.is_some_and(|b| std::fs::create_dir_all(data_dir()).and_then(|_| std::fs::write(at(name), b)).is_ok())
}
pub fn get(name: &str) -> Option<String> {
    let b = std::fs::read(at(name)).ok()?;
    String::from_utf8(turned(&b, |i, o| unsafe { CryptUnprotectData(i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, o) })?).ok()
}
pub fn there(name: &str) -> bool {
    at(name).is_file()
}
pub fn forget(name: &str) {
    let _ = std::fs::remove_file(at(name));
}
