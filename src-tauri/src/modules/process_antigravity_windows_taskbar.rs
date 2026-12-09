use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io;
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Command;
use windows::core::{Interface, BSTR, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    DuplicateHandle, DUPLICATE_SAME_ACCESS, HANDLE, RPC_E_CHANGED_MODE,
};
use windows::Win32::Globalization::{
    CompareStringOrdinal, CSTR_EQUAL, CSTR_GREATER_THAN, CSTR_LESS_THAN,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, IPersistFile,
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, STGM_READ,
};
use windows::Win32::System::Console::{
    GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetCurrentProcess,
    InitializeProcThreadAttributeList, UpdateProcThreadAttribute, CREATE_NEW_PROCESS_GROUP,
    CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, EXTENDED_STARTUPINFO_PRESENT,
    LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    STARTF_TITLEISAPPID, STARTF_USESTDHANDLES, STARTUPINFOEXW, STARTUPINFOW,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
use windows::Win32::UI::Shell::{
    FOLDERID_UserPinned, SHGetKnownFolderPath, ShellLink, KF_FLAG_DEFAULT,
};

pub(super) const APP_ID: &str = "com.google.antigravity";
const APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

pub(super) fn main_has_matching_taskbar_pin() -> bool {
    let Ok(folder) = (unsafe { SHGetKnownFolderPath(&FOLDERID_UserPinned, KF_FLAG_DEFAULT, None) })
    else {
        return false;
    };
    let path = unsafe { PathBuf::from(OsString::from_wide(folder.as_wide())) };
    unsafe { CoTaskMemFree(Some(folder.0.cast())) };
    has_pinned_app_id(&path.join("TaskBar"), APP_ID)
}

pub(super) fn has_pinned_app_id(folder: &Path, app_id: &str) -> bool {
    let Ok(shortcuts) = fs::read_dir(folder) else {
        return false;
    };
    let apartment = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if apartment.is_err() && apartment != RPC_E_CHANGED_MODE {
        return false;
    }
    let expected: Vec<_> = app_id.encode_utf16().collect();
    let found = shortcuts.flatten().any(|entry| {
        entry
            .path()
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            && read_shortcut_app_id(&entry.path()).is_some_and(|id| id.as_wide() == expected)
    });
    if apartment.is_ok() {
        unsafe { CoUninitialize() };
    }
    found
}

fn read_shortcut_app_id(path: &Path) -> Option<BSTR> {
    let path = wide_nul(path.as_os_str()).ok()?;
    // Load only the metadata: do not resolve or invoke the shortcut's launcher.
    unsafe {
        let link: IPersistFile = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.Load(PCWSTR(path.as_ptr()), STGM_READ).ok()?;
        let props: IPropertyStore = link.cast().ok()?;
        BSTR::try_from(&props.GetValue(&APP_USER_MODEL_ID).ok()?).ok()
    }
}

pub(super) fn spawn_with_app_id(
    command: &Command,
    app_id: &OsStr,
    detach: bool,
) -> io::Result<u32> {
    let executable = wide_nul(command.get_program())?;
    let directory = command
        .get_current_dir()
        .map(|dir| wide_nul(dir.as_os_str()))
        .transpose()?;
    let mut title = wide_nul(app_id)?;
    let mut command_line = Vec::new();
    for argument in std::iter::once(command.get_program()).chain(command.get_args()) {
        if !command_line.is_empty() {
            command_line.push(b' ' as u16);
        }
        append_argument(&mut command_line, argument)?;
    }
    command_line.push(0);
    let environment = environment_block(command)?;

    let stdio = child_stdio(detach)?;
    let handles = stdio
        .each_ref()
        .map(|handle| HANDLE(handle.as_raw_handle()));
    let mut attributes = HandleList::new(&handles)?;
    let startup = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: size_of::<STARTUPINFOEXW>() as u32,
            lpTitle: PWSTR(title.as_mut_ptr()),
            dwFlags: STARTF_TITLEISAPPID | STARTF_USESTDHANDLES,
            hStdInput: handles[0],
            hStdOutput: handles[1],
            hStdError: handles[2],
            ..Default::default()
        },
        lpAttributeList: attributes.as_mut_ptr(),
    };
    let mut info = PROCESS_INFORMATION::default();
    let mut flags = CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT;
    if detach {
        flags |= CREATE_NEW_PROCESS_GROUP;
    }
    unsafe {
        CreateProcessW(
            PCWSTR(executable.as_ptr()),
            PWSTR(command_line.as_mut_ptr()),
            None,
            None,
            true,
            flags,
            environment.as_ref().map(|block| block.as_ptr().cast()),
            PCWSTR(
                directory
                    .as_ref()
                    .map_or(std::ptr::null(), |path| path.as_ptr()),
            ),
            std::ptr::from_ref(&startup).cast::<STARTUPINFOW>(),
            &mut info,
        )
        .map_err(io::Error::other)?;
        drop(OwnedHandle::from_raw_handle(info.hThread.0));
        drop(OwnedHandle::from_raw_handle(info.hProcess.0));
    }
    Ok(info.dwProcessId)
}

// CreateProcessW takes a string. Escape quotes and backslashes using the same
// ordinary argument rules as Command.
fn append_argument(line: &mut Vec<u16>, argument: &OsStr) -> io::Result<()> {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    let arg = wide_value(argument)?;
    let quoted = arg.is_empty() || arg.iter().any(|&c| c == b' ' as u16 || c == b'\t' as u16);
    if quoted {
        line.push(QUOTE);
    }
    let mut backslashes = 0;
    for c in arg {
        if c == BACKSLASH {
            backslashes += 1;
        } else {
            if c == QUOTE {
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
            }
            backslashes = 0;
        }
        line.push(c);
    }
    if quoted {
        line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
        line.push(QUOTE);
    }
    Ok(())
}

#[derive(Eq)]
struct EnvKey(Vec<u16>);

impl Ord for EnvKey {
    fn cmp(&self, other: &Self) -> Ordering {
        match unsafe { CompareStringOrdinal(&self.0, &other.0, true) } {
            CSTR_LESS_THAN => Ordering::Less,
            CSTR_EQUAL => Ordering::Equal,
            CSTR_GREATER_THAN => Ordering::Greater,
            _ => self.0.cmp(&other.0),
        }
    }
}

impl PartialOrd for EnvKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for EnvKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

fn environment_block(command: &Command) -> io::Result<Option<Vec<u16>>> {
    if command.get_envs().len() == 0 {
        return Ok(None);
    }
    let mut vars: BTreeMap<_, _> = std::env::vars_os()
        .map(|(key, value)| (EnvKey(key.encode_wide().collect()), value))
        .collect();
    for (key, value) in command.get_envs() {
        let key = EnvKey(wide_value(key)?);
        if let Some(value) = value {
            vars.insert(key, value.to_os_string());
        } else {
            vars.remove(&key);
        }
    }
    let mut block = Vec::new();
    for (key, value) in vars {
        block.extend(key.0);
        block.push(b'=' as u16);
        block.extend(wide_nul(&value)?);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(Some(block))
}

fn child_stdio(detach: bool) -> io::Result<[OwnedHandle; 3]> {
    let null_file = OpenOptions::new().read(true).write(true).open("NUL")?;
    let null = HANDLE(null_file.as_raw_handle());
    let duplicate = |handle| unsafe {
        let process = GetCurrentProcess();
        let mut copy = HANDLE::default();
        DuplicateHandle(
            process,
            handle,
            process,
            &mut copy,
            0,
            true,
            DUPLICATE_SAME_ACCESS,
        )
        .map_err(io::Error::other)?;
        Ok::<_, io::Error>(OwnedHandle::from_raw_handle(copy.0))
    };
    let inherit = |kind| {
        if detach {
            null
        } else {
            unsafe { GetStdHandle(kind) }
                .ok()
                .filter(|handle| !handle.is_invalid())
                .unwrap_or(null)
        }
    };
    Ok([
        duplicate(inherit(STD_INPUT_HANDLE))?,
        duplicate(inherit(STD_OUTPUT_HANDLE))?,
        duplicate(inherit(STD_ERROR_HANDLE))?,
    ])
}

struct HandleList(Vec<usize>);

impl HandleList {
    fn new(handles: &[HANDLE; 3]) -> io::Result<Self> {
        let mut size = 0;
        unsafe {
            let _ = InitializeProcThreadAttributeList(
                LPPROC_THREAD_ATTRIBUTE_LIST::default(),
                1,
                0,
                &mut size,
            );
        }
        let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
        let ptr = LPPROC_THREAD_ATTRIBUTE_LIST(buffer.as_mut_ptr().cast());
        unsafe { InitializeProcThreadAttributeList(ptr, 1, 0, &mut size) }
            .map_err(io::Error::other)?;
        let mut list = Self(buffer);
        unsafe {
            UpdateProcThreadAttribute(
                list.as_mut_ptr(),
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                Some(handles.as_ptr().cast()),
                size_of_val(handles),
                None,
                None,
            )
        }
        .map_err(io::Error::other)?;
        Ok(list)
    }

    fn as_mut_ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.0.as_mut_ptr().cast())
    }
}

impl Drop for HandleList {
    fn drop(&mut self) {
        unsafe { DeleteProcThreadAttributeList(self.as_mut_ptr()) };
    }
}

fn wide_value(value: &OsStr) -> io::Result<Vec<u16>> {
    let wide: Vec<_> = value.encode_wide().collect();
    if wide.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "embedded NUL"));
    }
    Ok(wide)
}

fn wide_nul(value: &OsStr) -> io::Result<Vec<u16>> {
    let mut wide = wide_value(value)?;
    wide.push(0);
    Ok(wide)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::UI::Shell::{CommandLineToArgvW, GetCurrentProcessExplicitAppUserModelID};

    #[test]
    fn windows_argument_quoting_preserves_proxy_and_launch_arguments() {
        let arguments = [
            r"C:\Custom Install\Antigravity.exe",
            "--reuse-window",
            "--proxy-server=http://127.0.0.1:7890",
            "--remote-debugging-port=4567",
            "",
            r#"with "quotes" and a final slash\"#,
            r#"two slashes before a \\"quote"#,
            "中文.txt",
        ];
        let mut line = Vec::new();
        for argument in arguments {
            if !line.is_empty() {
                line.push(b' ' as u16);
            }
            append_argument(&mut line, OsStr::new(argument)).unwrap();
        }
        line.push(0);
        let mut count = 0;
        let values = unsafe { CommandLineToArgvW(PCWSTR(line.as_ptr()), &mut count) };
        assert!(!values.is_null());
        let parsed = unsafe {
            let args = std::slice::from_raw_parts(values, count as usize);
            let args: Vec<_> = args.iter().map(|arg| arg.to_string().unwrap()).collect();
            let _ = LocalFree(HLOCAL(values.cast()));
            args
        };
        assert_eq!(parsed, arguments);
    }

    #[test]
    fn startup_identity_matches_the_requested_app_id() {
        const RECEIPT: &str = "COCKPIT_TEST_TASKBAR_APP_ID_RECEIPT";
        const TEST_APP_ID: &str = "CockpitTools.TaskbarTest";
        if let Some(path) = std::env::var_os(RECEIPT) {
            let id = unsafe { GetCurrentProcessExplicitAppUserModelID().unwrap() };
            let name = unsafe { id.to_string().unwrap() };
            unsafe { CoTaskMemFree(Some(id.0.cast())) };
            fs::write(path, name).unwrap();
            return;
        }

        let dir = tempfile::tempdir().unwrap();
        let receipt = dir.path().join("app-id");
        // The test runner names tests relative to the crate root.
        let module = module_path!().split_once("::").unwrap().1;
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args([
                "--exact",
                &format!("{module}::startup_identity_matches_the_requested_app_id"),
            ])
            .env(RECEIPT, &receipt);
        spawn_with_app_id(&child, OsStr::new(TEST_APP_ID), true).unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            if fs::read_to_string(&receipt).is_ok_and(|value| value == TEST_APP_ID) {
                return;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "child did not report the requested AppUserModelID"
            );
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
}
