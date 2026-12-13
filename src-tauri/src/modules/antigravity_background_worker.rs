//! Windows launcher for the Cockpit worker (the first hop, before the hidden desktop).
//! Stable CommandExt can set creation flags but not STARTUPINFO.dwFlags.
use super::super::Input;
use super::{command_line, wide};
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    fs::File,
    io,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::ExitStatusExt,
    },
    process::{Command, ExitStatus, Output},
};
use tokio::process::{ChildStderr, ChildStdin, ChildStdout};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::{
            SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, WAIT_OBJECT_0, WAIT_TIMEOUT,
        },
        System::Threading::{
            CreateProcessW, DeleteProcThreadAttributeList, GetExitCodeProcess,
            InitializeProcThreadAttributeList, TerminateProcess, UpdateProcThreadAttribute,
            WaitForSingleObject, CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT,
            EXTENDED_STARTUPINFO_PRESENT, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_FORCEOFFFEEDBACK, STARTF_USESTDHANDLES,
            STARTUPINFOEXW, STARTUPINFOW,
        },
    },
};

pub(crate) struct Child {
    process: OwnedHandle,
    pub(crate) stdin: Option<ChildStdin>,
    pub(crate) stdout: Option<ChildStdout>,
    pub(crate) stderr: Option<ChildStderr>,
}

impl Child {
    pub(crate) fn start_kill(&mut self) -> io::Result<()> {
        let process = HANDLE(self.process.as_raw_handle());
        // The worker owns the kill-on-close job for the entire CLI tree.
        unsafe {
            if WaitForSingleObject(process, 0) != WAIT_OBJECT_0 {
                TerminateProcess(process, 1)?;
            }
        }
        Ok(())
    }

    pub(crate) async fn kill(&mut self) -> io::Result<()> {
        self.start_kill()?;
        self.wait().await.map(|_| ())
    }

    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus> {
        drop(self.stdin.take());
        // A readiness notification may win a select! while the language server
        // stays alive. Bound each OS wait so cancellation releases the pool thread.
        loop {
            let handle = self.process.try_clone()?;
            let status = tokio::task::spawn_blocking(move || unsafe {
                let process = HANDLE(handle.as_raw_handle());
                match WaitForSingleObject(process, 500) {
                    WAIT_TIMEOUT => Ok(None),
                    WAIT_OBJECT_0 => {
                        let mut code = 0;
                        GetExitCodeProcess(process, &mut code)?;
                        Ok(Some(ExitStatus::from_raw(code)))
                    }
                    _ => Err(io::Error::last_os_error()),
                }
            })
            .await??;
            if let Some(status) = status {
                return Ok(status);
            }
        }
    }

    pub(crate) async fn wait_with_output(mut self) -> io::Result<Output> {
        use tokio::io::AsyncReadExt;
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut out = self.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let mut err = self.stderr.take();
        let (status, _, _) = tokio::try_join!(self.wait(), out.read_to_end(&mut stdout), async {
            if let Some(pipe) = &mut err {
                pipe.read_to_end(&mut stderr).await?;
            }
            Ok(())
        })?;
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    }

    #[cfg(test)]
    pub(crate) fn id(&self) -> u32 {
        unsafe {
            windows::Win32::System::Threading::GetProcessId(HANDLE(self.process.as_raw_handle()))
        }
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.start_kill();
    }
}

// Command::get_envs exposes only changes. Merge the worker's ASCII overrides
// case-insensitively so a removed credential cannot survive under a different case.
fn environment(command: &Command) -> io::Result<Vec<u16>> {
    let key = |name: &OsStr| {
        let mut key = name.to_owned();
        key.make_ascii_uppercase();
        key
    };
    let mut vars: BTreeMap<OsString, _> = std::env::vars_os()
        .map(|(name, value)| (key(&name), (name, value)))
        .collect();
    for (name, value) in command.get_envs() {
        if let Some(value) = value {
            vars.insert(key(name), (name.to_owned(), value.to_owned()));
        } else {
            vars.remove(&key(name));
        }
    }
    let mut block = Vec::new();
    for (name, value) in vars.into_values() {
        let start = block.len();
        block.extend(name.encode_wide());
        block.push(b'=' as u16);
        block.extend(value.encode_wide());
        if block[start..].contains(&0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

pub(in super::super) fn spawn(command: &Command, input: Input) -> io::Result<Child> {
    let application = wide(command.get_program());
    let mut line = command_line(command.get_program(), command.get_args())?;
    let cwd = command.get_current_dir().map(|dir| wide(dir.as_os_str()));
    if cwd.as_ref().is_some_and(|s| s[..s.len() - 1].contains(&0)) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let env = environment(command)?;

    let (input_handle, stdin) = match input {
        Input::Null => (OwnedHandle::from(File::open("NUL")?), None),
        Input::Piped => {
            let (read, write) = io::pipe()?;
            (
                read.into(),
                Some(ChildStdin::from_std(OwnedHandle::from(write).into())?),
            )
        }
    };
    let (out, output_handle) = io::pipe()?;
    let (err, error_handle) = io::pipe()?;
    let stdout = ChildStdout::from_std(OwnedHandle::from(out).into())?;
    let stderr = ChildStderr::from_std(OwnedHandle::from(err).into())?;
    let handles = [
        HANDLE(input_handle.as_raw_handle()),
        HANDLE(output_handle.as_raw_handle()),
        HANDLE(error_handle.as_raw_handle()),
    ];

    // Concurrent workers must not inherit one another's pipes and hold EOF open.
    let mut size = 0;
    unsafe {
        let _ = InitializeProcThreadAttributeList(Default::default(), 1, 0, &mut size);
    }
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
    let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
    let startup = STARTUPINFOEXW {
        StartupInfo: STARTUPINFOW {
            cb: size_of::<STARTUPINFOEXW>() as u32,
            dwFlags: STARTF_USESTDHANDLES | STARTF_FORCEOFFFEEDBACK,
            hStdInput: handles[0],
            hStdOutput: handles[1],
            hStdError: handles[2],
            ..Default::default()
        },
        lpAttributeList: list,
    };
    let mut result = PROCESS_INFORMATION::default();
    // SAFETY: storage and the selected child handles remain live until the
    // attribute list is deleted. All Win32 strings are NUL-terminated.
    unsafe {
        for handle in handles {
            SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT)?;
        }
        InitializeProcThreadAttributeList(list, 1, 0, &mut size)?;
        let created = UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            Some(handles.as_ptr().cast()),
            size_of_val(&handles),
            None,
            None,
        )
        .and_then(|_| {
            CreateProcessW(
                PCWSTR(application.as_ptr()),
                PWSTR(line.as_mut_ptr()),
                None,
                None,
                true,
                CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                Some(env.as_ptr().cast()),
                cwd.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr())),
                &startup.StartupInfo,
                &mut result,
            )
        });
        DeleteProcThreadAttributeList(list);
        created?;
        drop(OwnedHandle::from_raw_handle(result.hThread.0));
        Ok(Child {
            process: OwnedHandle::from_raw_handle(result.hProcess.0),
            stdin,
            stdout: Some(stdout),
            stderr: Some(stderr),
        })
    }
}
