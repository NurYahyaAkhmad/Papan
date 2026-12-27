//! Per-user option, written only on explicit selection in the context menu.
use std::{os::windows::ffi::OsStrExt, ptr::null_mut};
use windows_sys::{
    core::w,
    Win32::{Foundation::*, System::Registry::*},
};
const RUN: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const ENTRY: *const u16 = w!("PapanDesktopWhiteboard");
fn command() -> Result<Vec<u16>, String> {
    let path = std::env::current_exe().map_err(|e| e.to_string())?;
    let value: Vec<u16> = std::iter::once(34)
        .chain(path.as_os_str().encode_wide())
        .chain("\" --login\0".encode_utf16())
        .collect();
    if value.len() > 260 {
        return Err("Lokasi Papan terlalu panjang untuk mulai otomatis.".into());
    }
    Ok(value)
}
fn error(e: u32) -> String {
    std::io::Error::from_raw_os_error(e as i32).to_string()
}
pub fn enabled() -> Result<bool, String> {
    let mut buf = [0u16; 512];
    let mut len = std::mem::size_of_val(&buf) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            ENTRY,
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    };
    if result == ERROR_FILE_NOT_FOUND {
        return Ok(false);
    }
    if result != ERROR_SUCCESS {
        return Err(error(result));
    }
    if &buf[..len as usize / 2] != command()?.as_slice() {
        return Err("Ada entri Papan dengan lokasi berbeda. Entri tersebut tidak diubah.".into());
    }
    Ok(true)
}
pub fn toggle() -> Result<bool, String> {
    let had = enabled()?;
    let cmd = command()?;
    unsafe {
        let mut k = null_mut();
        let err = RegOpenKeyExW(HKEY_CURRENT_USER, RUN, 0, KEY_SET_VALUE, &mut k);
        if err != 0 {
            return Err(error(err));
        }
        let result = if had {
            RegDeleteValueW(k, ENTRY)
        } else {
            RegSetValueExW(
                k,
                ENTRY,
                0,
                REG_SZ,
                cmd.as_ptr().cast(),
                (cmd.len() * 2) as _,
            )
        };
        RegCloseKey(k);
        if result != 0 {
            return Err(error(result));
        }
    }
    enabled()
}
