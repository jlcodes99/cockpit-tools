//! Additional caller check for the Windows native messaging host. Chromium
//! creates both pipe servers before launching the executable. An argument or
//! a parent PID alone does not establish who receives our replies. This check
//! still requires the separate, short-lived selection made in Cockpit.
use std::{
    io::{self, ErrorKind},
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::Path,
};
use windows::{
    core::PWSTR,
    Win32::{
        Foundation::{BOOL, FILETIME, HANDLE, WAIT_TIMEOUT},
        System::{
            Console::{GetStdHandle, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE},
            Threading::{
                GetCurrentProcess, GetProcessTimes, OpenProcess, QueryFullProcessImageNameW,
                WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SYNCHRONIZE,
            },
        },
    },
};
use winreg::{
    enums::{HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_WOW64_64KEY},
    RegKey,
};

#[link(name = "kernel32")]
extern "system" {
    fn GetNamedPipeServerProcessId(pipe: HANDLE, pid: *mut u32) -> BOOL;
}

fn denied() -> io::Error {
    ErrorKind::PermissionDenied.into()
}

fn pipe_server(pipe: HANDLE) -> io::Result<u32> {
    let mut pid = 0;
    // SAFETY: the standard handle is borrowed, and the output lives through the call.
    unsafe { GetNamedPipeServerProcessId(pipe, &mut pid).ok()? };
    if pid == 0 {
        return Err(denied());
    }
    Ok(pid)
}

fn created(process: HANDLE) -> io::Result<u64> {
    let mut start = FILETIME::default();
    // SAFETY: each output has distinct storage for the duration of the call.
    unsafe {
        GetProcessTimes(
            process,
            &mut start,
            &mut FILETIME::default(),
            &mut FILETIME::default(),
            &mut FILETIME::default(),
        )?;
    }
    Ok(u64::from(start.dwHighDateTime) << 32 | u64::from(start.dwLowDateTime))
}

fn installed_edge(image: &str) -> io::Result<bool> {
    // Do not use environment variables, per-user App Paths or user-writable
    // installations. Also reject links that resolve outside the expected path.
    let machine = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion",
        KEY_QUERY_VALUE | KEY_WOW64_64KEY,
    )?;
    for key in ["ProgramFilesDir", "ProgramFilesDir (x86)"] {
        let Ok(root) = machine.get_value::<String, _>(key) else {
            continue;
        };
        let path = Path::new(&root).join(r"Microsoft\Edge\Application\msedge.exe");
        if path.is_absolute() && path.as_os_str().eq_ignore_ascii_case(image) {
            let resolved = path.canonicalize()?;
            return Ok(resolved
                .to_str()
                .and_then(|name| name.strip_prefix(r"\\?\"))
                .is_some_and(|name| name.eq_ignore_ascii_case(image)));
        }
    }
    Ok(false)
}

/// Retain the returned handle until the port is closed.
pub(super) fn verify() -> io::Result<OwnedHandle> {
    // SAFETY: stdio handles remain borrowed. OpenProcess returns one owned
    // handle which is closed on every error path or by the caller on success.
    unsafe {
        let input = GetStdHandle(STD_INPUT_HANDLE)?;
        let output = GetStdHandle(STD_OUTPUT_HANDLE)?;
        let pid = pipe_server(input)?;
        if input == output || pid != pipe_server(output)? {
            return Err(denied());
        }
        let process = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            false,
            pid,
        )?;
        let browser = OwnedHandle::from_raw_handle(process.0);
        // A process reusing an exited server's PID cannot predate this host.
        if created(process)? > created(GetCurrentProcess())? {
            return Err(denied());
        }
        let mut image = vec![0; 32768];
        let mut len = image.len() as u32;
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(image.as_mut_ptr()),
            &mut len,
        )?;
        let image = String::from_utf16(&image[..len as usize]).map_err(|_| denied())?;
        if !installed_edge(&image)? || WaitForSingleObject(process, 0) != WAIT_TIMEOUT {
            return Err(denied());
        }
        Ok(browser)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_executable_name_or_user_install_does_not_establish_browser_identity() {
        for path in [
            "msedge.exe",
            r"C:\Users\Example\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge Beta\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe.bak",
            r"C:\Program Files\Microsoft\Edge\Application\..\msedge.exe",
        ] {
            assert!(!installed_edge(path).unwrap());
        }
    }
}
