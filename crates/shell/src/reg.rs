//! A thin, safe layer over the Win32 registry: create a path one key at a time (so the caller knows every key it
//! made, parents included), set and read string values, delete, and list a subtree (the tests' before and after).

use std::io::Error;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteTreeW, RegDeleteValueW, RegEnumKeyExW,
    RegEnumValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_CREATED_NEW_KEY, REG_DWORD,
    REG_OPTION_NON_VOLATILE, REG_SZ,
};

/// Which hive a path lives in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}

impl Hive {
    fn handle(self) -> HKEY {
        match self {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        }
    }
}

/// An open key, closed when dropped.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: the handle came from RegCreateKeyExW or RegOpenKeyExW and is closed exactly once.
        unsafe { RegCloseKey(self.0) };
    }
}

fn check(code: u32) -> Result<(), Error> {
    if code == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(Error::from_raw_os_error(code as i32))
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Whether a key is opened to change it or only to look: looking never asks for write access, which a standard
/// account does not have under HKLM (asking for it turned "does another app hold this?" into "access denied").
#[derive(Clone, Copy)]
enum Access {
    Look,
    Change,
}

fn open(hive: Hive, path: &str, access: Access) -> Result<Option<Key>, Error> {
    let mut key: HKEY = null_mut();
    let p = wide(path);
    let sam = match access {
        Access::Look => KEY_READ,
        Access::Change => KEY_READ | KEY_WRITE,
    };
    // SAFETY: `p` is NUL-terminated and outlives the call; `key` is written only on success.
    let code = unsafe { RegOpenKeyExW(hive.handle(), p.as_ptr(), 0, sam, &mut key) };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    check(code)?;
    Ok(Some(Key(key)))
}

/// Whether the key at `path` exists.
pub fn exists(hive: Hive, path: &str) -> Result<bool, Error> {
    Ok(open(hive, path, Access::Look)?.is_some())
}

/// Opens or creates `path` one level at a time and returns the keys this call created, shallowest first.
pub fn create_path(hive: Hive, path: &str) -> Result<Vec<String>, Error> {
    let mut created = Vec::new();
    let mut so_far = String::new();
    for part in path.split('\\').filter(|p| !p.is_empty()) {
        if !so_far.is_empty() {
            so_far.push('\\');
        }
        so_far.push_str(part);
        let mut key: HKEY = null_mut();
        let mut disposition = 0u32;
        let p = wide(&so_far);
        // SAFETY: `p` is NUL-terminated; the out-pointers are valid for the call.
        check(unsafe {
            RegCreateKeyExW(
                hive.handle(),
                p.as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_READ | KEY_WRITE,
                null(),
                &mut key,
                &mut disposition,
            )
        })?;
        drop(Key(key));
        if disposition == REG_CREATED_NEW_KEY {
            created.push(so_far.clone());
        }
    }
    Ok(created)
}

/// The string value `name` ("" for the key's default) at `path`, if the key and value exist.
pub fn read(hive: Hive, path: &str, name: &str) -> Result<Option<String>, Error> {
    let Some(key) = open(hive, path, Access::Look)? else {
        return Ok(None);
    };
    let n = wide(name);
    let mut kind = 0u32;
    let mut len = 0u32;
    // SAFETY: a size query (no buffer); `n` is NUL-terminated.
    let code =
        unsafe { RegQueryValueExW(key.0, n.as_ptr(), null(), &mut kind, null_mut(), &mut len) };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    check(code)?;
    let mut buf = vec![0u16; (len as usize).div_ceil(2)];
    // SAFETY: `buf` holds `len` bytes.
    check(unsafe {
        RegQueryValueExW(
            key.0,
            n.as_ptr(),
            null(),
            &mut kind,
            buf.as_mut_ptr().cast(),
            &mut len,
        )
    })?;
    buf.truncate(len as usize / 2);
    while buf.last() == Some(&0) {
        buf.pop();
    }
    Ok(Some(String::from_utf16_lossy(&buf)))
}

/// Sets the string value `name` at the existing key `path`.
pub fn write(hive: Hive, path: &str, name: &str, value: &str) -> Result<(), Error> {
    let key = open(hive, path, Access::Change)?
        .ok_or_else(|| Error::from_raw_os_error(ERROR_FILE_NOT_FOUND as i32))?;
    let n = wide(name);
    let v = wide(value);
    // SAFETY: `v` holds the string and its NUL, `v.len() * 2` bytes.
    check(unsafe {
        RegSetValueExW(
            key.0,
            n.as_ptr(),
            0,
            REG_SZ,
            v.as_ptr().cast(),
            (v.len() * 2) as u32,
        )
    })
}

/// The DWORD value `name` at `path`, if the key and a DWORD of that name exist.
pub fn read_dword(hive: Hive, path: &str, name: &str) -> Result<Option<u32>, Error> {
    let Some(key) = open(hive, path, Access::Look)? else {
        return Ok(None);
    };
    let n = wide(name);
    let (mut kind, mut value, mut len) = (0u32, 0u32, 4u32);
    // SAFETY: `value` holds four bytes, as `len` says.
    let code = unsafe {
        RegQueryValueExW(
            key.0,
            n.as_ptr(),
            null(),
            &mut kind,
            (&mut value as *mut u32).cast(),
            &mut len,
        )
    };
    if code == ERROR_FILE_NOT_FOUND || kind != REG_DWORD {
        return Ok(None);
    }
    check(code)?;
    Ok(Some(value))
}

/// Sets the DWORD value `name` at the existing key `path`.
pub fn write_dword(hive: Hive, path: &str, name: &str, value: u32) -> Result<(), Error> {
    let key = open(hive, path, Access::Change)?
        .ok_or_else(|| Error::from_raw_os_error(ERROR_FILE_NOT_FOUND as i32))?;
    let n = wide(name);
    let bytes = value.to_le_bytes();
    // SAFETY: four bytes, REG_DWORD's size.
    check(unsafe { RegSetValueExW(key.0, n.as_ptr(), 0, REG_DWORD, bytes.as_ptr(), 4) })
}

/// Deletes the value `name` at `path`; nothing to do when either is gone.
pub fn delete_value(hive: Hive, path: &str, name: &str) -> Result<(), Error> {
    let Some(key) = open(hive, path, Access::Change)? else {
        return Ok(());
    };
    let n = wide(name);
    // SAFETY: `n` is NUL-terminated.
    let code = unsafe { RegDeleteValueW(key.0, n.as_ptr()) };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    check(code)
}

/// Deletes the key at `path` with everything under it; nothing to do when it is gone.
pub fn delete_tree(hive: Hive, path: &str) -> Result<(), Error> {
    let p = wide(path);
    // SAFETY: `p` is NUL-terminated. RegDeleteTreeW empties the key; RegDeleteKeyW removes the key itself.
    let code = unsafe { RegDeleteTreeW(hive.handle(), p.as_ptr()) };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    check(code)?;
    let code = unsafe { RegDeleteKeyW(hive.handle(), p.as_ptr()) };
    if code == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    check(code)
}

/// Deletes the key at `path` only if nothing is left in it (no subkey, no value): a key the app created under a
/// shared name may since have been given another app's entries. True when it was deleted (or was already gone).
pub fn delete_if_empty(hive: Hive, path: &str) -> Result<bool, Error> {
    match subtree(hive, path)?.len() {
        0 => Ok(true),
        1 => {
            let p = wide(path);
            // SAFETY: `p` is NUL-terminated; the key has no subkeys or values.
            check(unsafe { RegDeleteKeyW(hive.handle(), p.as_ptr()) })?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// Every key and string value under `path`, sorted: `key` lines and `key\tname=value` lines.
pub fn subtree(hive: Hive, path: &str) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    walk(hive, path, &mut out)?;
    out.sort();
    Ok(out)
}

fn walk(hive: Hive, path: &str, out: &mut Vec<String>) -> Result<(), Error> {
    let Some(key) = open(hive, path, Access::Look)? else {
        return Ok(());
    };
    out.push(path.to_string());
    let mut names = Vec::new();
    for i in 0.. {
        let mut buf = [0u16; 16_384];
        let mut len = buf.len() as u32;
        // SAFETY: `buf` holds `len` characters; only the name is asked for.
        let code = unsafe {
            RegEnumValueW(
                key.0,
                i,
                buf.as_mut_ptr(),
                &mut len,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if code == ERROR_NO_MORE_ITEMS {
            break;
        }
        check(code)?;
        names.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    for name in names {
        let value = read(hive, path, &name)?.unwrap_or_default();
        out.push(format!("{path}\t{name}={value}"));
    }
    let mut children = Vec::new();
    for i in 0.. {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        // SAFETY: `buf` holds `len` characters (a key name is at most 255).
        let code = unsafe {
            RegEnumKeyExW(
                key.0,
                i,
                buf.as_mut_ptr(),
                &mut len,
                null(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if code == ERROR_NO_MORE_ITEMS {
            break;
        }
        check(code)?;
        children.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    drop(key);
    for child in children {
        walk(hive, &format!("{path}\\{child}"), out)?;
    }
    Ok(())
}
