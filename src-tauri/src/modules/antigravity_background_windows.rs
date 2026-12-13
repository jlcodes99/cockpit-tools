use std::{
    collections::BTreeMap,
    ffi::{c_void, OsStr, OsString},
    fs::File,
    future::Future,
    io::{self, Read as _, Write as _},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::{CommandExt, ExitStatusExt},
    },
    path::Path,
    process::{self, Command, ExitStatus, Output, Stdio},
    sync::Mutex,
    task::{Context, Poll, Waker},
    thread,
};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::windows::named_pipe::{NamedPipeServer, PipeMode, ServerOptions},
    sync::oneshot,
};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::{
            DuplicateHandle, GetHandleInformation, SetHandleInformation, BOOLEAN,
            DUPLICATE_SAME_ACCESS, ERROR_ACCESS_DENIED, HANDLE, HANDLE_FLAG_INHERIT,
            INVALID_HANDLE_VALUE, WAIT_OBJECT_0, WAIT_TIMEOUT,
        },
        System::{
            Console::{
                GetConsoleMode, GetStdHandle, SetStdHandle, CONSOLE_MODE, STD_ERROR_HANDLE,
                STD_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
            },
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
                TH32CS_SNAPPROCESS,
            },
            JobObjects::{
                AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
                SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            },
            Pipes::{GetNamedPipeClientProcessId, GetNamedPipeServerProcessId},
            StationsAndDesktops::{
                CloseDesktop, CreateDesktopW, OpenDesktopW, DESKTOP_CONTROL_FLAGS,
                DESKTOP_CREATEWINDOW, DESKTOP_READOBJECTS, HDESK,
            },
            Threading::{
                CreateProcessW, GetCurrentProcess, GetExitCodeProcess, RegisterWaitForSingleObject,
                TerminateProcess, UnregisterWaitEx, WaitForSingleObject, CREATE_NO_WINDOW,
                CREATE_UNICODE_ENVIRONMENT, INFINITE, PROCESS_INFORMATION, STARTF_FORCEOFFFEEDBACK,
                STARTF_USESTDHANDLES, STARTUPINFOW, WT_EXECUTEINWAITTHREAD, WT_EXECUTEONLYONCE,
            },
        },
    },
};

pub(super) const RUN_ARG: &str = "--antigravity-background-worker";
pub(super) const PID_MODE: &str = "pid";
pub(super) const DIRECT_MODE: &str = "direct";
const SCRIPT_PID_MODE: &str = "script-pid";
const SCRIPT_DIRECT_MODE: &str = "script-direct";
const DESKTOP_PREFIX: &str = "CockpitAntigravityBackground-";
static SHARED_DESKTOP_NAME: Mutex<Option<String>> = Mutex::new(None);
const BOOTSTRAP_ENV: &str = "COCKPIT_ANTIGRAVITY_WORKER_STDIO";
const BOOTSTRAP_PREFIX: &str = r"\\.\pipe\cockpit-antigravity-stdio-";
const BOOTSTRAP_READY: u8 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackgroundStdio {
    Inherit,
    Null,
    Piped,
}

impl BackgroundStdio {
    pub(crate) fn null() -> Self {
        Self::Null
    }

    pub(crate) fn piped() -> Self {
        Self::Piped
    }
}

pub(crate) struct BackgroundCommand {
    inner: Command,
    stdin: Option<BackgroundStdio>,
    stdout: Option<BackgroundStdio>,
    stderr: Option<BackgroundStdio>,
    kill_on_drop: bool,
}

impl BackgroundCommand {
    pub(crate) fn new(program: impl AsRef<OsStr>) -> Self {
        Self {
            inner: Command::new(program),
            stdin: None,
            stdout: None,
            stderr: None,
            kill_on_drop: false,
        }
    }

    pub(crate) fn arg(&mut self, arg: impl AsRef<OsStr>) -> &mut Self {
        self.inner.arg(arg);
        self
    }

    pub(crate) fn args<I, S>(&mut self, args: I) -> &mut Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.inner.args(args);
        self
    }

    pub(crate) fn env(&mut self, key: impl AsRef<OsStr>, val: impl AsRef<OsStr>) -> &mut Self {
        self.inner.env(key, val);
        self
    }

    pub(crate) fn envs<I, K, V>(&mut self, vars: I) -> &mut Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: AsRef<OsStr>,
        V: AsRef<OsStr>,
    {
        self.inner.envs(vars);
        self
    }

    pub(crate) fn env_remove(&mut self, key: impl AsRef<OsStr>) -> &mut Self {
        self.inner.env_remove(key);
        self
    }

    pub(crate) fn current_dir(&mut self, dir: impl AsRef<Path>) -> &mut Self {
        self.inner.current_dir(dir);
        self
    }

    pub(crate) fn stdin(&mut self, cfg: BackgroundStdio) -> &mut Self {
        self.stdin = Some(cfg);
        self
    }

    pub(crate) fn stdout(&mut self, cfg: BackgroundStdio) -> &mut Self {
        self.stdout = Some(cfg);
        self
    }

    pub(crate) fn stderr(&mut self, cfg: BackgroundStdio) -> &mut Self {
        self.stderr = Some(cfg);
        self
    }

    pub(crate) fn kill_on_drop(&mut self, kill_on_drop: bool) -> &mut Self {
        self.kill_on_drop = kill_on_drop;
        self
    }

    #[cfg(test)]
    pub(crate) fn as_std(&self) -> &Command {
        &self.inner
    }

    pub(crate) async fn spawn(&mut self) -> io::Result<BackgroundChild> {
        let (mut child, handoff) = self.spawn_worker(
            self.stdin.unwrap_or(BackgroundStdio::Inherit),
            self.stdout.unwrap_or(BackgroundStdio::Inherit),
            self.stderr.unwrap_or(BackgroundStdio::Inherit),
        )?;
        handoff.complete(&child).await?;
        child.kill_on_drop = self.kill_on_drop;
        Ok(child)
    }

    pub(crate) async fn output(&mut self) -> io::Result<Output> {
        let (mut child, handoff) = self.spawn_worker(
            self.stdin.unwrap_or(BackgroundStdio::Null),
            BackgroundStdio::Piped,
            BackgroundStdio::Piped,
        )?;
        handoff.complete(&child).await?;
        child.kill_on_drop = self.kill_on_drop;
        child.wait_with_output().await
    }

    fn spawn_worker(
        &self,
        stdin_cfg: BackgroundStdio,
        stdout_cfg: BackgroundStdio,
        stderr_cfg: BackgroundStdio,
    ) -> io::Result<(BackgroundChild, StdioHandoff)> {
        let program = self.inner.get_program();
        let application = wide(program);
        let mut command_line = Vec::new();
        append_quoted_arg(&mut command_line, program);
        for arg in self.inner.get_args() {
            command_line.push(b' ' as u16);
            append_quoted_arg(&mut command_line, arg);
        }
        command_line.push(0);

        let current_dir = self
            .inner
            .get_current_dir()
            .map(|dir| wide(dir.as_os_str()));
        let cwd_ptr = current_dir
            .as_ref()
            .map_or(PCWSTR::null(), |dir| PCWSTR(dir.as_ptr()));

        let (stdin, stdin_handle) = prepare_child_stdio(stdin_cfg, STD_INPUT_HANDLE, true)?;
        let (stdout, stdout_handle) = prepare_child_stdio(stdout_cfg, STD_OUTPUT_HANDLE, false)?;
        let (stderr, stderr_handle) = prepare_child_stdio(stderr_cfg, STD_ERROR_HANDLE, false)?;
        let pipe_name = format!("{BOOTSTRAP_PREFIX}{}", uuid::Uuid::new_v4().simple());
        let pipe = new_pipe(&pipe_name)?;
        let env_block = build_windows_environment_block(
            self.inner
                .get_envs()
                .chain([(OsStr::new(BOOTSTRAP_ENV), Some(OsStr::new(&pipe_name)))]),
        )
        .expect("worker environment contains bootstrap pipe");

        // Host-side pipe handles must never be inheritable, even briefly:
        // ordinary std::process::Command spawns do not share our locks.
        // Transfer them only after CreateProcessW returns the exact worker
        // process handle and the bootstrap pipe confirms its client's PID.
        let startup = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            dwFlags: STARTF_FORCEOFFFEEDBACK,
            ..Default::default()
        };
        let mut child = PROCESS_INFORMATION::default();
        unsafe {
            CreateProcessW(
                PCWSTR(application.as_ptr()),
                PWSTR(command_line.as_mut_ptr()),
                None,
                None,
                false,
                CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
                Some(env_block.as_ptr().cast()),
                cwd_ptr,
                &startup,
                &mut child,
            )?;
            drop(OwnedHandle::from_raw_handle(child.hThread.0));
        }

        let process = unsafe { OwnedHandle::from_raw_handle(child.hProcess.0) };
        Ok((
            BackgroundChild {
                stdin,
                stdout,
                stderr,
                process,
                pid: child.dwProcessId,
                // A dropped or failed bootstrap must not strand a worker.
                kill_on_drop: true,
                exited: None,
            },
            StdioHandoff {
                pipe,
                endpoints: [stdin_handle, stdout_handle, stderr_handle],
            },
        ))
    }
}

pub(crate) struct BackgroundChild {
    pub(crate) stdin: Option<NamedPipeServer>,
    pub(crate) stdout: Option<NamedPipeServer>,
    pub(crate) stderr: Option<NamedPipeServer>,
    process: OwnedHandle,
    pid: u32,
    kill_on_drop: bool,
    exited: Option<ExitStatus>,
}

impl BackgroundChild {
    #[cfg(test)]
    pub(crate) fn id(&self) -> Option<u32> {
        if self.exited.is_some() {
            None
        } else {
            Some(self.pid)
        }
    }

    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if let Some(status) = self.exited {
            return Ok(Some(status));
        }
        let handle = HANDLE(self.process.as_raw_handle());
        let outcome = unsafe { WaitForSingleObject(handle, 0) };
        if outcome == WAIT_TIMEOUT {
            return Ok(None);
        }
        if outcome != WAIT_OBJECT_0 {
            return Err(io::Error::last_os_error());
        }
        let mut code = 0u32;
        unsafe { GetExitCodeProcess(handle, &mut code) }?;
        let status = ExitStatus::from_raw(code);
        self.exited = Some(status);
        Ok(Some(status))
    }

    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus> {
        drop(self.stdin.take());
        if let Some(status) = self.try_wait()? {
            return Ok(status);
        }
        let handle = HANDLE(self.process.as_raw_handle());
        let (guard, rx) = WaitingGuard::register(handle)?;
        let _ = rx.await;
        drop(guard);
        self.try_wait()?.ok_or_else(|| {
            io::Error::other("Antigravity background worker signaled before reporting exit status")
        })
    }

    pub(crate) fn start_kill(&mut self) -> io::Result<()> {
        if self.try_wait()?.is_some() {
            return Ok(());
        }
        let handle = HANDLE(self.process.as_raw_handle());
        match unsafe { TerminateProcess(handle, 1) } {
            Ok(()) => Ok(()),
            Err(error) => {
                if error.code() == ERROR_ACCESS_DENIED.to_hresult() && self.try_wait()?.is_some() {
                    return Ok(());
                }
                Err(error.into())
            }
        }
    }

    pub(crate) async fn kill(&mut self) -> io::Result<()> {
        self.start_kill()?;
        self.wait().await?;
        Ok(())
    }

    pub(crate) async fn wait_with_output(mut self) -> io::Result<Output> {
        drop(self.stdin.take());
        let stdout = self.stdout.take();
        let stderr = self.stderr.take();
        let read_pipe = |pipe: Option<NamedPipeServer>| async move {
            let mut buf = Vec::new();
            if let Some(mut pipe) = pipe {
                pipe.read_to_end(&mut buf).await?;
            }
            Ok::<_, io::Error>(buf)
        };
        let (status, stdout, stderr) =
            tokio::try_join!(self.wait(), read_pipe(stdout), read_pipe(stderr))?;
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    }
}

impl Drop for BackgroundChild {
    fn drop(&mut self) {
        if self.kill_on_drop && self.exited.is_none() {
            let _ = self.start_kill();
        }
    }
}

struct WaitingGuard {
    wait_object: HANDLE,
    tx: *mut Option<oneshot::Sender<()>>,
}

// SAFETY: `wait_object` is only passed to `UnregisterWaitEx` in `Drop`, and
// `tx` is exclusively accessed by the one-shot kernel wait callback until
// `UnregisterWaitEx(..., INVALID_HANDLE_VALUE)` guarantees no callback runs.
unsafe impl Send for WaitingGuard {}
unsafe impl Sync for WaitingGuard {}

impl WaitingGuard {
    fn register(handle: HANDLE) -> io::Result<(Self, oneshot::Receiver<()>)> {
        let (tx, rx) = oneshot::channel();
        let tx_ptr = Box::into_raw(Box::new(Some(tx)));
        let mut wait_object = HANDLE::default();
        let result = unsafe {
            RegisterWaitForSingleObject(
                &mut wait_object,
                handle,
                Some(wait_callback),
                Some(tx_ptr.cast()),
                INFINITE,
                WT_EXECUTEINWAITTHREAD | WT_EXECUTEONLYONCE,
            )
        };
        if let Err(error) = result {
            // SAFETY: registration failed, so the callback can never execute.
            unsafe { drop(Box::from_raw(tx_ptr)) };
            return Err(error.into());
        }
        Ok((
            Self {
                wait_object,
                tx: tx_ptr,
            },
            rx,
        ))
    }
}

impl Drop for WaitingGuard {
    fn drop(&mut self) {
        unsafe {
            // Wait for any in-flight callback to finish before freeing `tx`.
            if UnregisterWaitEx(self.wait_object, INVALID_HANDLE_VALUE).is_ok() {
                drop(Box::from_raw(self.tx));
            }
        }
    }
}

unsafe extern "system" fn wait_callback(ctx: *mut c_void, _timer_fired: BOOLEAN) {
    let slot = unsafe { &mut *(ctx as *mut Option<oneshot::Sender<()>>) };
    if let Some(tx) = slot.take() {
        let _ = tx.send(());
    }
}

struct StdioHandoff {
    pipe: NamedPipeServer,
    endpoints: [OwnedHandle; 3],
}

impl StdioHandoff {
    async fn complete(mut self, child: &BackgroundChild) -> io::Result<()> {
        let (wait, exited) = WaitingGuard::register(HANDLE(child.process.as_raw_handle()))?;
        let result = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            tokio::select! {
                result = self.pipe.connect() => result?,
                _ = exited => return Err(io::Error::other("Antigravity worker exited before stdio setup")),
            }
            // After connection, EOF on the bootstrap pipe handles early
            // exit without racing a valid ACK from a very short-lived worker.
            self.transfer(child).await
        })
        .await;
        drop(wait);
        result.map_err(|_| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "Antigravity worker stdio setup timed out",
            )
        })?
    }

    async fn transfer(&mut self, child: &BackgroundChild) -> io::Result<()> {
        let mut client_pid = 0;
        // No stdio handle or data is sent to any other client.
        unsafe {
            GetNamedPipeClientProcessId(HANDLE(self.pipe.as_raw_handle()), &mut client_pid)?;
        }
        if client_pid != child.pid {
            return Err(io::Error::other(
                "Antigravity worker stdio client did not match child",
            ));
        }
        let message = self.duplicate_into_worker(child)?;
        self.pipe.write_all(&message).await?;
        if self.pipe.read_u8().await? != BOOTSTRAP_READY {
            return Err(io::Error::other("Antigravity worker rejected stdio setup"));
        }
        Ok(())
    }

    fn duplicate_into_worker(&self, child: &BackgroundChild) -> io::Result<[u8; 24]> {
        let mut message = [0; 24];
        for (endpoint, bytes) in self.endpoints.iter().zip(message.chunks_exact_mut(8)) {
            let mut remote = HANDLE::default();
            // The new inheritable handle belongs ONLY to the worker. That
            // single-purpose process must pass stdio on to the CLI or relay.
            unsafe {
                DuplicateHandle(
                    GetCurrentProcess(),
                    HANDLE(endpoint.as_raw_handle()),
                    HANDLE(child.process.as_raw_handle()),
                    &mut remote,
                    0,
                    true,
                    DUPLICATE_SAME_ACCESS,
                )?;
            }
            bytes.copy_from_slice(&(remote.0 as usize as u64).to_le_bytes());
        }
        Ok(message)
    }
}

fn worker_parent_pid() -> io::Result<u32> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0)? };
    // SAFETY: CreateToolhelp32Snapshot returned a new handle.
    let snapshot = unsafe { OwnedHandle::from_raw_handle(snapshot.0) };
    let snapshot_handle = HANDLE(snapshot.as_raw_handle());
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    unsafe { Process32FirstW(snapshot_handle, &mut entry)? };
    let pid = process::id();
    while entry.th32ProcessID != pid {
        unsafe { Process32NextW(snapshot_handle, &mut entry)? };
    }
    Ok(entry.th32ParentProcessID)
}

fn install_worker_stdio() -> io::Result<Option<[OwnedHandle; 3]>> {
    let Some(name) = std::env::var_os(BOOTSTRAP_ENV) else {
        return Ok(None);
    };
    // Do not give the CLI or batch relay the bootstrap environment variable.
    std::env::remove_var(BOOTSTRAP_ENV);
    let invalid = || io::Error::other("Invalid Antigravity worker stdio pipe");
    let nonce = name
        .to_str()
        .and_then(|name| name.strip_prefix(BOOTSTRAP_PREFIX))
        .ok_or_else(invalid)?;
    if nonce.len() != 32 || !nonce.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let mut pipe = File::options().read(true).write(true).open(name)?;
    let mut server_pid = 0;
    unsafe {
        GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut server_pid)?;
    }
    if worker_parent_pid()? != server_pid {
        return Err(invalid());
    }

    let mut message = [0; 24];
    pipe.read_exact(&mut message)?;
    let mut handles = Vec::with_capacity(3);
    for bytes in message.chunks_exact(8) {
        let raw = usize::try_from(u64::from_le_bytes(bytes.try_into().unwrap()))
            .map_err(|_| invalid())?;
        let handle = HANDLE(raw as *mut c_void);
        if handle.is_invalid()
            || handles
                .iter()
                .any(|existing: &OwnedHandle| existing.as_raw_handle() == handle.0)
        {
            return Err(invalid());
        }
        let mut flags = 0;
        unsafe { GetHandleInformation(handle, &mut flags) }?;
        if flags & HANDLE_FLAG_INHERIT.0 == 0 {
            return Err(invalid());
        }
        // SAFETY: the verified launcher duplicated each handle into this
        // worker, giving it ownership. Keep it open as the installed stream.
        handles.push(unsafe { OwnedHandle::from_raw_handle(handle.0) });
    }
    let handles: [OwnedHandle; 3] = handles.try_into().expect("three stdio streams");
    for (kind, handle) in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
        .into_iter()
        .zip(&handles)
    {
        unsafe { SetStdHandle(kind, HANDLE(handle.as_raw_handle())) }?;
    }
    pipe.write_all(&[BOOTSTRAP_READY])?;
    Ok(Some(handles))
}

#[derive(Clone, Debug)]
struct EnvKey {
    upper: Vec<u16>,
}

impl EnvKey {
    fn new(key: &OsStr) -> Self {
        Self {
            upper: key
                .to_string_lossy()
                .to_uppercase()
                .encode_utf16()
                .collect(),
        }
    }
}

impl PartialEq for EnvKey {
    fn eq(&self, other: &Self) -> bool {
        self.upper == other.upper
    }
}

impl Eq for EnvKey {}

impl PartialOrd for EnvKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for EnvKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.upper.cmp(&other.upper)
    }
}

fn build_windows_environment_block<'a>(
    overrides: impl Iterator<Item = (&'a OsStr, Option<&'a OsStr>)>,
) -> Option<Vec<u16>> {
    let overrides: Vec<_> = overrides.collect();
    if overrides.is_empty() {
        return None;
    }

    let mut env: BTreeMap<EnvKey, (OsString, OsString)> = BTreeMap::new();
    for (key, value) in std::env::vars_os() {
        env.insert(EnvKey::new(key.as_os_str()), (key, value));
    }
    for (key, value) in overrides {
        let env_key = EnvKey::new(key);
        match value {
            Some(value) => {
                env.insert(env_key, (key.to_os_string(), value.to_os_string()));
            }
            None => {
                env.remove(&env_key);
            }
        }
    }

    let mut block = Vec::new();
    for (_, (key, value)) in env {
        let key_wide: Vec<u16> = key.encode_wide().collect();
        let value_wide: Vec<u16> = value.encode_wide().collect();
        if key_wide.is_empty()
            || key_wide.contains(&(b'=' as u16))
            || key_wide.contains(&0)
            || value_wide.contains(&0)
        {
            continue;
        }
        block.extend_from_slice(&key_wide);
        block.push(b'=' as u16);
        block.extend_from_slice(&value_wide);
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Some(block)
}

fn new_pipe(name: &str) -> io::Result<NamedPipeServer> {
    ServerOptions::new()
        .first_pipe_instance(true)
        .max_instances(1)
        .reject_remote_clients(true)
        .access_inbound(true)
        .access_outbound(true)
        .pipe_mode(PipeMode::Byte)
        .create(name)
}

fn create_pipe_pair(child_reads: bool) -> io::Result<(NamedPipeServer, OwnedHandle)> {
    let pipe_name = format!(
        r"\\.\pipe\cockpit-antigravity-bg-{}-{}",
        process::id(),
        uuid::Uuid::new_v4().simple()
    );
    let server = new_pipe(&pipe_name)?;
    let child_file = File::options()
        .read(child_reads)
        .write(!child_reads)
        .open(&pipe_name)?;

    // The client end is already open, so `connect()` transitions the server
    // into connected state and schedules overlapped reads synchronously.
    {
        let mut connect = std::pin::pin!(server.connect());
        let mut cx = Context::from_waker(Waker::noop());
        match connect.as_mut().poll(&mut cx) {
            Poll::Ready(Ok(())) => {}
            Poll::Ready(Err(error)) => return Err(error),
            Poll::Pending => {
                return Err(io::Error::other(
                    "Antigravity background pipe did not connect immediately",
                ));
            }
        }
    }

    Ok((server, OwnedHandle::from(child_file)))
}

fn prepare_child_stdio(
    cfg: BackgroundStdio,
    std_id: STD_HANDLE,
    child_reads: bool,
) -> io::Result<(Option<NamedPipeServer>, OwnedHandle)> {
    if cfg == BackgroundStdio::Piped {
        let (server, child) = create_pipe_pair(child_reads)?;
        return Ok((Some(server), child));
    }
    if cfg == BackgroundStdio::Inherit {
        if let Ok(raw) = unsafe { GetStdHandle(std_id) } {
            // Console handles cannot be duplicated into a separate child.
            // The hidden worker doesn't attach to the parent's console.
            let is_console = unsafe { GetConsoleMode(raw, &mut CONSOLE_MODE::default()) }.is_ok();
            if !raw.is_invalid() && !is_console {
                let mut dup = HANDLE::default();
                let current = unsafe { GetCurrentProcess() };
                if unsafe {
                    DuplicateHandle(
                        current,
                        raw,
                        current,
                        &mut dup,
                        0,
                        false,
                        DUPLICATE_SAME_ACCESS,
                    )
                }
                .is_ok()
                {
                    return Ok((None, unsafe { OwnedHandle::from_raw_handle(dup.0) }));
                }
            }
        }
    }
    let null = File::options().read(true).write(true).open("NUL")?;
    Ok((None, OwnedHandle::from(null)))
}

pub(super) fn shared_desktop_name() -> io::Result<String> {
    let mut shared = SHARED_DESKTOP_NAME
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(name) = shared.as_ref() {
        return Ok(name.clone());
    }

    // Creating a desktop can associate it with the calling thread, so keep
    // creation off threads used by the GUI or async runtime.
    let name = thread::Builder::new()
        .spawn(|| -> io::Result<_> {
            let name = format!("{DESKTOP_PREFIX}{}", process::id());
            let wide_name = wide(OsStr::new(&name));
            // Keep this non-inheritable handle open until the host exits so
            // the desktop survives even when no workers are running.
            let _desktop = unsafe {
                CreateDesktopW(
                    PCWSTR(wide_name.as_ptr()),
                    PCWSTR::null(),
                    None,
                    DESKTOP_CONTROL_FLAGS(0),
                    DESKTOP_CREATEWINDOW.0,
                    None,
                )
            }?;
            Ok(name)
        })?
        .join()
        .map_err(|_| io::Error::other("Antigravity desktop setup thread panicked"))??;
    *shared = Some(name.clone());
    Ok(name)
}

fn wide(name: &OsStr) -> Vec<u16> {
    name.encode_wide().chain(Some(0)).collect()
}

struct Desktop(HDESK);

impl Desktop {
    fn open(name: &[u16]) -> io::Result<Self> {
        // Keep the desktop available if the host exits while this worker runs.
        let desktop = unsafe {
            OpenDesktopW(
                PCWSTR(name.as_ptr()),
                DESKTOP_CONTROL_FLAGS(0),
                false,
                DESKTOP_READOBJECTS.0,
            )
        }?;
        Ok(Self(desktop))
    }
}

impl Drop for Desktop {
    fn drop(&mut self) {
        // SAFETY: this handle is owned here and the worker never attaches to it.
        let _ = unsafe { CloseDesktop(self.0) };
    }
}

fn join_worker_job() -> io::Result<OwnedHandle> {
    // The OS closes this non-inheritable handle when the worker exits or is killed.
    let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }?;
    // SAFETY: CreateJobObjectW returned a new owned HANDLE.
    let job = unsafe { OwnedHandle::from_raw_handle(job.0) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    let handle = HANDLE(job.as_raw_handle());
    unsafe {
        SetInformationJobObject(
            handle,
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            std::mem::size_of_val(&limits) as u32,
        )?;
        // Joining before spawning ensures every descendant is covered, even if
        // its parent exits or the host times out while reading the output.
        AssignProcessToJobObject(handle, GetCurrentProcess())?;
    }
    Ok(job)
}

fn exit_with_error(error: io::Error) -> ! {
    eprintln!("Antigravity background worker: {error}");
    process::exit(1)
}

fn append_quoted_arg(command_line: &mut Vec<u16>, arg: &OsStr) {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    command_line.push(QUOTE);
    let mut backslashes = 0;
    for unit in arg.encode_wide() {
        if unit == BACKSLASH {
            backslashes += 1;
            continue;
        }
        // Double the backslashes before a quote, then escape that quote.
        if unit == QUOTE {
            command_line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
        }
        command_line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
        command_line.push(unit);
        backslashes = 0;
    }
    command_line.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2));
    command_line.push(QUOTE);
}

fn spawn_cli(
    desktop: &mut [u16],
    binary: &OsStr,
    args: impl IntoIterator<Item = OsString>,
    report_pid: bool,
) -> io::Result<(OwnedHandle, u32)> {
    let application = wide(binary);
    let mut command_line = Vec::new();
    append_quoted_arg(&mut command_line, binary);
    for arg in args {
        command_line.push(b' ' as u16);
        append_quoted_arg(&mut command_line, arg.as_ref());
    }
    command_line.push(0);

    let stdin = unsafe { GetStdHandle(STD_INPUT_HANDLE) }.ok();
    let stdout = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) }.ok();
    // The ACP worker keeps stderr for the PID and discards CLI diagnostics.
    let stderr = (!report_pid)
        .then(|| unsafe { GetStdHandle(STD_ERROR_HANDLE) }.ok())
        .flatten();
    let null = if stdin.is_none() || stdout.is_none() || stderr.is_none() {
        let file = File::options().read(true).write(true).open("NUL")?;
        unsafe {
            SetHandleInformation(
                HANDLE(file.as_raw_handle()),
                HANDLE_FLAG_INHERIT.0,
                HANDLE_FLAG_INHERIT,
            )
        }?;
        Some(file)
    } else {
        None
    };
    let null_handle = null
        .as_ref()
        .map_or(HANDLE::default(), |file| HANDLE(file.as_raw_handle()));
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        // Explicitly assign the desktop and suppress Windows startup cursor
        // feedback (`IDC_APPSTARTING`) for CLI and script relay processes.
        lpDesktop: PWSTR(desktop.as_mut_ptr()),
        dwFlags: STARTF_USESTDHANDLES | STARTF_FORCEOFFFEEDBACK,
        hStdInput: stdin.unwrap_or(null_handle),
        hStdOutput: stdout.unwrap_or(null_handle),
        hStdError: stderr.unwrap_or(null_handle),
        ..Default::default()
    };
    let mut child = PROCESS_INFORMATION::default();
    unsafe {
        CreateProcessW(
            PCWSTR(application.as_ptr()),
            PWSTR(command_line.as_mut_ptr()),
            None,
            None,
            true,
            CREATE_NO_WINDOW,
            None,
            PCWSTR::null(),
            &startup,
            &mut child,
        )?;
        drop(OwnedHandle::from_raw_handle(child.hThread.0));
        Ok((
            OwnedHandle::from_raw_handle(child.hProcess.0),
            child.dwProcessId,
        ))
    }
}

fn run_on_hidden_desktop(
    name: &OsStr,
    binary: &OsStr,
    args: impl IntoIterator<Item = OsString>,
    report_pid: bool,
) -> ! {
    let mut name = wide(name);
    let _desktop = Desktop::open(&name).unwrap_or_else(|error| exit_with_error(error));
    let _job = join_worker_job().unwrap_or_else(|error| exit_with_error(error));
    let is_script = Path::new(binary)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("cmd") || ext.eq_ignore_ascii_case("bat"));
    let (child, pid) = if is_script {
        // Run Rust's batch-file launcher inside the assigned desktop so it
        // handles cmd.exe quoting and reports the same process PID as before.
        let relay = std::env::current_exe().unwrap_or_else(|error| exit_with_error(error));
        let mode = if report_pid {
            SCRIPT_PID_MODE
        } else {
            SCRIPT_DIRECT_MODE
        };
        let relay_args = [RUN_ARG.into(), mode.into(), binary.to_owned()];
        spawn_cli(
            &mut name,
            relay.as_os_str(),
            relay_args.into_iter().chain(args),
            false,
        )
    } else {
        spawn_cli(&mut name, binary, args, report_pid)
    }
    .unwrap_or_else(|error| exit_with_error(error));
    if report_pid && !is_script {
        eprintln!("{pid}");
    }
    wait_for_cli(child);
}

fn run_script(binary: &OsStr, args: impl Iterator<Item = OsString>, report_pid: bool) -> ! {
    let mut command = Command::new(binary);
    command.args(args).creation_flags(CREATE_NO_WINDOW.0);
    if report_pid {
        command.stderr(Stdio::null());
    }
    let child = command
        .spawn()
        .unwrap_or_else(|error| exit_with_error(error));
    if report_pid {
        eprintln!("{}", child.id());
    }
    wait_for_cli(child.into());
}

fn wait_for_cli(child: OwnedHandle) -> ! {
    let child = HANDLE(child.as_raw_handle());
    if unsafe { WaitForSingleObject(child, INFINITE) } != WAIT_OBJECT_0 {
        exit_with_error(io::Error::last_os_error());
    }
    let mut status = 0;
    unsafe { GetExitCodeProcess(child, &mut status) }
        .unwrap_or_else(|error| exit_with_error(error.into()));
    process::exit(status as i32);
}

pub(crate) fn try_run() -> Option<i32> {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() != Some(OsStr::new(RUN_ARG)) {
        return None;
    }
    let mode = args.next();
    let mode = mode.as_deref().and_then(OsStr::to_str);
    let report_pid = match mode {
        Some(PID_MODE | SCRIPT_PID_MODE) => true,
        Some(DIRECT_MODE | SCRIPT_DIRECT_MODE) => false,
        _ => return Some(2),
    };
    if matches!(mode, Some(SCRIPT_PID_MODE | SCRIPT_DIRECT_MODE)) {
        let Some(binary) = args.next() else {
            return Some(2);
        };
        run_script(&binary, args, report_pid);
    }
    let Some(name) = args.next() else {
        return Some(2);
    };
    let Some(binary) = args.next() else {
        return Some(2);
    };
    let _stdio = match install_worker_stdio() {
        Ok(stdio) => stdio,
        Err(error) => exit_with_error(error),
    };
    run_on_hidden_desktop(&name, &binary, args, report_pid);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        time::Duration,
    };
    use windows::Win32::System::{
        StationsAndDesktops::{GetThreadDesktop, GetUserObjectInformationW, UOI_NAME},
        Threading::{
            GetCurrentThreadId, GetStartupInfoW, OpenProcess, CREATE_NEW_CONSOLE,
            PROCESS_SYNCHRONIZE,
        },
    };

    const STAGE: &str = "COCKPIT_TEST_ANTIGRAVITY_BACKGROUND_DESKTOP_STAGE";
    const FIXTURE_DESKTOP: &str = "COCKPIT_TEST_ANTIGRAVITY_BACKGROUND_DESKTOP_NAME";
    const FIXTURE_ARGUMENT: &str = "测试 with a \\\"quote and a trailing slash\\";

    fn fixture(stage: &str) -> Command {
        let thread = std::thread::current();
        let test = thread.name().unwrap();
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", test, "--nocapture", "--include-ignored"])
            .env(STAGE, stage);
        command
    }

    fn worker_fixture() -> Command {
        let mut worker = fixture("worker");
        worker
            .creation_flags(CREATE_NO_WINDOW.0)
            .env(FIXTURE_DESKTOP, shared_desktop_name().unwrap());
        worker
    }

    fn background_worker_fixture() -> BackgroundCommand {
        let thread = std::thread::current();
        let test = thread.name().unwrap();
        let mut worker = BackgroundCommand::new(std::env::current_exe().unwrap());
        worker
            .args(["--exact", test, "--nocapture", "--include-ignored"])
            .env(STAGE, "worker")
            .env(FIXTURE_DESKTOP, shared_desktop_name().unwrap());
        worker
    }

    fn run_worker_fixture(report_pid: bool) -> ! {
        let name = std::env::var_os(FIXTURE_DESKTOP).unwrap();
        // Only the test for this worker runs in the fixture process.
        std::env::set_var(STAGE, "cli");
        let mut cli = fixture("cli");
        cli.args(["--skip", FIXTURE_ARGUMENT]);
        run_on_hidden_desktop(
            &name,
            cli.get_program(),
            cli.get_args().map(OsStr::to_owned),
            report_pid,
        );
    }

    fn desktop_name() -> String {
        let mut buffer = [0u16; 256];
        unsafe {
            let desktop = GetThreadDesktop(GetCurrentThreadId()).unwrap();
            GetUserObjectInformationW(
                HANDLE(desktop.0),
                UOI_NAME,
                Some(buffer.as_mut_ptr().cast()),
                std::mem::size_of_val(&buffer) as u32,
                None,
            )
            .unwrap();
        }
        String::from_utf16_lossy(&buffer[..buffer.iter().position(|value| *value == 0).unwrap()])
    }

    #[test]
    fn sequential_and_parallel_workers_share_a_private_desktop_with_their_descendants() {
        assert_worker_desktop_reuse(CREATE_NO_WINDOW.0);
    }

    #[test]
    #[ignore = "creates a console and requires an isolated Windows runner"]
    fn forced_console_descendant_uses_the_private_desktop() {
        assert_worker_desktop_reuse(CREATE_NEW_CONSOLE.0);
    }

    fn assert_worker_desktop_reuse(descendant_flags: u32) {
        match std::env::var(STAGE).as_deref() {
            Ok("worker") => run_worker_fixture(false),
            Ok("cli") => {
                let output = fixture("descendant")
                    .creation_flags(descendant_flags)
                    .output()
                    .unwrap();
                assert!(output.status.success(), "{:?}", output);
                let desktop = desktop_name();
                assert!(desktop.starts_with(DESKTOP_PREFIX));
                assert!(
                    String::from_utf8_lossy(&output.stdout).contains(&format!("desktop={desktop}"))
                );
                println!("desktop={desktop}");
                // Keep the fixture alive while its caller holds stdin open.
                io::stdin().read_line(&mut String::new()).unwrap();
            }
            Ok("descendant") => println!("desktop={}", desktop_name()),
            _ => {
                let caller_desktop = desktop_name();
                let shared_name = shared_desktop_name().unwrap();
                assert_ne!(shared_name, caller_desktop);
                assert_eq!(desktop_name(), caller_desktop);
                let marker = format!("desktop={shared_name}");

                let output = worker_fixture().output().unwrap();
                assert!(output.status.success(), "{output:?}");
                let stdout = String::from_utf8_lossy(&output.stdout);
                assert!(stdout.lines().any(|line| line == marker), "{stdout}");
                // No worker is running. The host still holds the desktop open.
                drop(Desktop::open(&wide(OsStr::new(&shared_name))).unwrap());

                let mut workers: Vec<_> = (0..2)
                    .map(|_| {
                        let mut worker = worker_fixture()
                            .stdin(Stdio::piped())
                            .stdout(Stdio::piped())
                            .spawn()
                            .unwrap();
                        let stdout = BufReader::new(worker.stdout.take().unwrap());
                        (worker, stdout)
                    })
                    .collect();
                // Observe both CLIs before allowing either one to exit.
                for (_, stdout) in &mut workers {
                    assert!(stdout
                        .lines()
                        .map_while(Result::ok)
                        .any(|line| line == marker));
                }
                for (mut worker, mut stdout) in workers {
                    drop(worker.stdin.take());
                    io::copy(&mut stdout, &mut io::sink()).unwrap();
                    assert!(worker.wait().unwrap().success());
                }
            }
        }
    }

    #[test]
    fn terminating_the_worker_stops_its_cli_process() {
        match std::env::var(STAGE).as_deref() {
            Ok("worker") => run_worker_fixture(false),
            Ok("cli") => {
                println!("cli-pid={}", process::id());
                io::stdout().flush().unwrap();
                std::thread::sleep(Duration::from_secs(10));
            }
            _ => {
                let mut worker = worker_fixture().stdout(Stdio::piped()).spawn().unwrap();
                let pid = BufReader::new(worker.stdout.take().unwrap())
                    .lines()
                    .map_while(Result::ok)
                    .find_map(|line| line.strip_prefix("cli-pid=")?.parse::<u32>().ok())
                    .expect("CLI fixture did not start");
                let handle = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.unwrap();
                let child = unsafe { OwnedHandle::from_raw_handle(handle.0) };
                worker.kill().unwrap();
                worker.wait().unwrap();
                let outcome = unsafe { WaitForSingleObject(HANDLE(child.as_raw_handle()), 2000) };
                assert_eq!(outcome, WAIT_OBJECT_0, "CLI process outlived its worker");
            }
        }
    }

    #[tokio::test]
    async fn pid_channel_preserves_cli_input_output_and_exit_status() {
        let _stdio = install_worker_stdio().unwrap();
        match std::env::var(STAGE).as_deref() {
            Ok("worker") => run_worker_fixture(true),
            Ok("cli") => {
                assert_eq!(std::env::args_os().last().unwrap(), FIXTURE_ARGUMENT);
                let mut request = String::new();
                io::stdin().read_line(&mut request).unwrap();
                println!("cli={}:{}", process::id(), request.trim_end());
                eprintln!("CLI diagnostics must not enter the PID channel");
                process::exit(7);
            }
            _ => {
                let mut worker = background_worker_fixture();
                let mut worker = worker
                    .stdin(BackgroundStdio::piped())
                    .stdout(BackgroundStdio::piped())
                    .stderr(BackgroundStdio::piped())
                    .kill_on_drop(true)
                    .spawn()
                    .await
                    .unwrap();
                tokio::time::timeout(Duration::from_secs(5), async {
                    let pid = super::super::child_pid(&mut worker).await.unwrap();
                    assert_ne!(Some(pid), worker.id());
                    let mut stdin = worker.stdin.take().unwrap();
                    stdin.write_all(b"initialize\n").await.unwrap();
                    drop(stdin);
                    let output = worker.wait_with_output().await.unwrap();
                    assert_eq!(output.status.code(), Some(7));
                    assert!(String::from_utf8_lossy(&output.stdout)
                        .contains(&format!("cli={pid}:initialize")));
                })
                .await
                .expect("the worker did not forward its CLI streams");
            }
        }
    }

    #[tokio::test]
    async fn worker_and_cli_suppress_cursor_feedback() {
        let _stdio = install_worker_stdio().unwrap();
        let feedback_off = || {
            let mut info = STARTUPINFOW::default();
            unsafe { GetStartupInfoW(&mut info) };
            (info.dwFlags.0 & STARTF_FORCEOFFFEEDBACK.0) != 0
        };
        match std::env::var(STAGE).as_deref() {
            Ok("worker") => {
                println!("worker_feedback_off={}", feedback_off());
                io::stdout().flush().unwrap();
                run_worker_fixture(false);
            }
            Ok("cli") => {
                println!("cli_feedback_off={}", feedback_off());
                io::stdout().flush().unwrap();
            }
            _ => {
                // Verify the public entry point builds a `BackgroundCommand`.
                let built = super::super::command(Path::new("agy.exe")).unwrap();
                let built_args: Vec<_> = built.as_std().get_args().collect();
                assert_eq!(built_args.first().copied(), Some(OsStr::new(RUN_ARG)));
                assert_eq!(built_args.get(1).copied(), Some(OsStr::new(DIRECT_MODE)));

                let mut worker = background_worker_fixture();
                let output = worker.output().await.unwrap();
                assert!(output.status.success(), "{output:?}");
                let stdout = String::from_utf8_lossy(&output.stdout);
                assert!(
                    stdout
                        .lines()
                        .any(|line| line == "worker_feedback_off=true"),
                    "expected worker STARTF_FORCEOFFFEEDBACK, got:\n{stdout}"
                );
                assert!(
                    stdout.lines().any(|line| line == "cli_feedback_off=true"),
                    "expected CLI STARTF_FORCEOFFFEEDBACK, got:\n{stdout}"
                );
            }
        }
    }

    #[tokio::test]
    async fn host_pipe_endpoints_are_not_inheritable() {
        for (config, id, child_reads) in [
            (BackgroundStdio::Piped, STD_INPUT_HANDLE, true),
            (BackgroundStdio::Piped, STD_OUTPUT_HANDLE, false),
            (BackgroundStdio::Piped, STD_ERROR_HANDLE, false),
            (BackgroundStdio::Null, STD_INPUT_HANDLE, true),
            (BackgroundStdio::Inherit, STD_OUTPUT_HANDLE, false),
        ] {
            let (_server, endpoint) = prepare_child_stdio(config, id, child_reads).unwrap();
            let mut flags = 0;
            unsafe { GetHandleInformation(HANDLE(endpoint.as_raw_handle()), &mut flags) }.unwrap();
            assert_eq!(flags & HANDLE_FLAG_INHERIT.0, 0, "{config:?}");
        }
    }

    #[tokio::test]
    async fn workers_collect_both_streams_while_an_ordinary_child_is_running() {
        let _stdio = install_worker_stdio().unwrap();
        match std::env::var(STAGE).as_deref() {
            Ok("worker") => run_worker_fixture(false),
            Ok("cli") => {
                println!("cli-stdout");
                eprintln!("cli-stderr");
            }
            Ok("ordinary") => {
                io::stdin().read_line(&mut String::new()).unwrap();
            }
            _ => {
                let mut ordinary = tokio::process::Command::from(fixture("ordinary"));
                ordinary
                    .creation_flags(CREATE_NO_WINDOW.0)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .kill_on_drop(true);
                let mut first = background_worker_fixture();
                let mut second = background_worker_fixture();
                first.kill_on_drop(true);
                second.kill_on_drop(true);
                let (mut ordinary, one, two) =
                    tokio::time::timeout(Duration::from_secs(10), async {
                        tokio::try_join!(
                            async { ordinary.spawn() },
                            first.output(),
                            second.output()
                        )
                    })
                    .await
                    .expect(
                        "worker output should reach EOF while the ordinary child is still running",
                    )
                    .unwrap();
                assert!(ordinary.try_wait().unwrap().is_none());
                for output in [one, two] {
                    assert!(output.status.success(), "{output:?}");
                    assert!(String::from_utf8_lossy(&output.stdout).contains("cli-stdout"));
                    assert!(String::from_utf8_lossy(&output.stderr).contains("cli-stderr"));
                }
            }
        }
    }

    #[tokio::test]
    async fn worker_exit_before_stdio_setup_returns_an_error() {
        if std::env::var_os(STAGE).is_some() {
            return;
        }
        let mut worker = background_worker_fixture();
        let err = worker.output().await.unwrap_err();
        assert!(
            err.to_string().contains("exited before stdio setup"),
            "{err}"
        );
    }

    #[tokio::test]
    async fn background_command_applies_env_overrides_and_working_directory() {
        let _stdio = install_worker_stdio().unwrap();
        const KEEP_KEY: &str = "COCKPIT_BG_TEST_KEEP";
        const REMOVE_KEY: &str = "COCKPIT_BG_TEST_REMOVE";
        match std::env::var(STAGE).as_deref() {
            Ok("worker") => {
                println!("cwd={}", std::env::current_dir().unwrap().display());
                println!("keep={}", std::env::var(KEEP_KEY).unwrap_or_default());
                println!("removed={}", std::env::var(REMOVE_KEY).is_err());
                io::stdout().flush().unwrap();
                process::exit(0);
            }
            _ => {
                let dir = tempfile::tempdir().unwrap();
                std::env::set_var(REMOVE_KEY, "must-be-cleared");
                let mut worker = background_worker_fixture();
                worker
                    .current_dir(dir.path())
                    .env(KEEP_KEY, "value-with-unicode-测试")
                    .env_remove("cockpit_bg_test_remove");
                let output = worker.output().await.unwrap();
                std::env::remove_var(REMOVE_KEY);
                assert!(output.status.success(), "{output:?}");
                let stdout = String::from_utf8_lossy(&output.stdout);
                let expected_cwd = format!("cwd={}", dir.path().display());
                assert!(
                    stdout
                        .lines()
                        .any(|line| line.eq_ignore_ascii_case(&expected_cwd)),
                    "unexpected cwd in output:\n{stdout}"
                );
                assert!(
                    stdout
                        .lines()
                        .any(|line| line == "keep=value-with-unicode-测试"),
                    "unexpected env value in output:\n{stdout}"
                );
                assert!(
                    stdout.lines().any(|line| line == "removed=true"),
                    "case-insensitive env_remove failed:\n{stdout}"
                );
            }
        }
    }
}
