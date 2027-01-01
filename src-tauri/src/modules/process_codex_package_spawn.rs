use crate::modules::windows_command::{command_line, environment, wide};
use std::io;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::process::Command;
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::{SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, WIN32_ERROR},
        System::Threading::{
            CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList,
            UpdateProcThreadAttribute, CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT,
            EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
            PROC_THREAD_ATTRIBUTE_DESKTOP_APP_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
            STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW,
        },
    },
};

// The validated client alone needs the helper's package identity. Do not
// impose it on applications launched later by the client or its workers.
// LaunchRequest::child_command inherits the working directory and environment
// with per-key overrides. Command does not expose whether env_clear was called.
pub(super) fn spawn_client(command: &Command) -> io::Result<u32> {
    // WinBase.h, PROC_THREAD_ATTRIBUTE_DESKTOP_APP_POLICY. Unlike the tree-wide
    // setting, this applies only to the process being created (issue #4229).
    const PROCESS_CREATION_DESKTOP_APP_BREAKAWAY_OVERRIDE: u32 = 0x04;
    let policy = PROCESS_CREATION_DESKTOP_APP_BREAKAWAY_OVERRIDE;
    let application = wide(command.get_program());
    let mut line = command_line(command.get_program(), command.get_args())?;
    let env = environment(command)?;
    let null = std::fs::File::options()
        .read(true)
        .write(true)
        .open("NUL")?;
    let handle = HANDLE(null.as_raw_handle());
    let mut size = 0;
    unsafe {
        let _ = InitializeProcThreadAttributeList(Default::default(), 2, 0, &mut size);
    }
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
    let startup = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: size_of::<STARTUPINFOEXW>() as u32,
            dwFlags: STARTF_USESTDHANDLES,
            hStdInput: handle,
            hStdOutput: handle,
            hStdError: handle,
            ..Default::default()
        },
        lpAttributeList: list,
    };
    let mut result = PROCESS_INFORMATION::default();
    // SAFETY: the two attribute values and the aligned list storage live until
    // DeleteProcThreadAttributeList. Only NUL is inherited. The application,
    // mutable command line and environment block are all NUL-terminated.
    unsafe {
        SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?;
        InitializeProcThreadAttributeList(list, 2, 0, &mut size)?;
        let created = (|| -> io::Result<()> {
            UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_DESKTOP_APP_POLICY as usize,
                Some(std::ptr::from_ref(&policy).cast()),
                size_of_val(&policy),
                None,
                None,
            )?;
            UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                Some(std::ptr::from_ref(&handle).cast()),
                size_of_val(&handle),
                None,
                None,
            )?;
            CreateProcessW(
                PCWSTR(application.as_ptr()),
                PWSTR(line.as_mut_ptr()),
                None,
                None,
                true,
                CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                Some(env.as_ptr().cast()),
                PCWSTR::null(),
                &startup.StartupInfo,
                &mut result,
            )
            .map_err(|err| {
                // Keep Win32 2/3 for the existing stale-registration retry.
                match WIN32_ERROR::from_error(&err) {
                    Some(code) => io::Error::from_raw_os_error(code.0 as i32),
                    None => err.into(),
                }
            })
        })();
        DeleteProcThreadAttributeList(list);
        created?;
        drop(OwnedHandle::from_raw_handle(result.hThread.0));
        drop(OwnedHandle::from_raw_handle(result.hProcess.0));
    }
    Ok(result.dwProcessId)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_client_preserves_the_win32_error_for_registration_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let command = Command::new(dir.path().join("Missing Client.exe"));
        let error = spawn_client(&command).unwrap_err();
        assert!(matches!(error.raw_os_error(), Some(2 | 3)), "{error}");
    }
}
