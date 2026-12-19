//! One local, bounded request per connection. Checks the process image path
//! and Windows logon. Browser authorization belongs to the calling layer.

use std::{
    io::{self, ErrorKind},
    mem::{size_of, size_of_val},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    sync::Mutex,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use sha2::{Digest, Sha256};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::{
        Foundation::{
            BOOL, ERROR_IO_PENDING, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, WAIT_TIMEOUT,
        },
        Security::{
            AddAccessAllowedAce, GetLengthSid, GetTokenInformation, InitializeAcl,
            InitializeSecurityDescriptor, IsValidSid, SetSecurityDescriptorControl,
            SetSecurityDescriptorDacl, TokenLogonSid, TokenSessionId, TokenUser, ACL, ACL_REVISION,
            PSECURITY_DESCRIPTOR, PSID, SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR,
            SE_DACL_PROTECTED, TOKEN_GROUPS, TOKEN_QUERY, TOKEN_USER,
        },
        Storage::FileSystem::{
            CreateFileW, ReadFile, WriteFile, FILE_FLAGS_AND_ATTRIBUTES,
            FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_READ_ATTRIBUTES,
            FILE_READ_DATA, FILE_SHARE_NONE, FILE_WRITE_DATA, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
            SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT, SYNCHRONIZE,
        },
        System::{
            Threading::{
                CreateEventW, GetCurrentProcess, OpenProcess, OpenProcessToken,
                QueryFullProcessImageNameW, WaitForSingleObject, INFINITE, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            },
            IO::{CancelIoEx, GetOverlappedResult, GetOverlappedResultEx, OVERLAPPED},
        },
    },
};
use zeroize::Zeroizing;

const MAX_FRAME: usize = 16 * 1024;
const TIMEOUT: Duration = Duration::from_secs(3);
const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x8;
// FILE_GENERIC_WRITE would also grant FILE_CREATE_PIPE_INSTANCE.
const CLIENT_ACCESS: u32 =
    FILE_READ_DATA.0 | FILE_WRITE_DATA.0 | FILE_READ_ATTRIBUTES.0 | SYNCHRONIZE.0;
static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);

// These five kernel32 functions are outside the project's windows feature set.
#[link(name = "kernel32")]
extern "system" {
    fn CreateNamedPipeW(
        name: PCWSTR,
        open_mode: FILE_FLAGS_AND_ATTRIBUTES,
        mode: u32,
        instances: u32,
        out_size: u32,
        in_size: u32,
        timeout: u32,
        attributes: *const SECURITY_ATTRIBUTES,
    ) -> HANDLE;
    fn ConnectNamedPipe(pipe: HANDLE, overlapped: *mut OVERLAPPED) -> BOOL;
    fn DisconnectNamedPipe(pipe: HANDLE) -> BOOL;
    fn GetNamedPipeClientProcessId(pipe: HANDLE, pid: *mut u32) -> BOOL;
    fn GetNamedPipeServerProcessId(pipe: HANDLE, pid: *mut u32) -> BOOL;
}

fn raw(h: &OwnedHandle) -> HANDLE {
    HANDLE(h.as_raw_handle())
}

fn denied() -> io::Error {
    ErrorKind::PermissionDenied.into()
}

#[derive(PartialEq)]
struct Identity {
    user: Vec<u32>,
    logon: Vec<u32>,
    session: u32,
    image: Vec<u16>,
}

impl Identity {
    fn read(process: HANDLE) -> io::Result<Self> {
        let mut image = vec![0; 32768];
        let mut len = image.len() as u32;
        let mut token = HANDLE::default();
        // SAFETY: the process is held by the caller. Token information for
        // these classes contains at most one SID, copied before storage expires.
        unsafe {
            QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(image.as_mut_ptr()),
                &mut len,
            )?;
            image.truncate(len as usize);
            OpenProcessToken(process, TOKEN_QUERY, &mut token)?;
            let token = OwnedHandle::from_raw_handle(token.0);
            let mut used = 0;
            let mut session = 0u32;
            GetTokenInformation(
                raw(&token),
                TokenSessionId,
                Some((&mut session as *mut u32).cast()),
                4,
                &mut used,
            )?;
            let sid = |kind| -> io::Result<Vec<u32>> {
                let mut buf = [0usize; 128];
                let mut used = 0;
                GetTokenInformation(
                    raw(&token),
                    kind,
                    Some(buf.as_mut_ptr().cast()),
                    size_of_val(&buf) as u32,
                    &mut used,
                )?;
                let ptr = if kind == TokenUser {
                    (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid
                } else {
                    let groups = &*buf.as_ptr().cast::<TOKEN_GROUPS>();
                    if groups.GroupCount != 1 {
                        return Err(denied());
                    }
                    groups.Groups[0].Sid
                };
                if ptr.0.is_null() || !IsValidSid(ptr).as_bool() {
                    return Err(denied());
                }
                // Windows SIDs consist of a two-DWORD header and DWORD
                // subauthorities. Keep the copy aligned for AddAccessAllowedAce.
                Ok(
                    std::slice::from_raw_parts(ptr.0.cast::<u32>(), GetLengthSid(ptr) as usize / 4)
                        .to_vec(),
                )
            };
            Ok(Self {
                user: sid(TokenUser)?,
                logon: sid(TokenLogonSid)?,
                session,
                image,
            })
        }
    }

    fn name(&self) -> Vec<u16> {
        let mut hash = Sha256::new();
        hash.update(self.session.to_le_bytes());
        for n in &self.logon {
            hash.update(n.to_le_bytes());
        }
        for n in &self.image {
            hash.update(n.to_le_bytes());
        }
        format!(r"\\.\pipe\CockpitTools-local-{:x}", hash.finalize())
            .encode_utf16()
            .chain([0])
            .collect()
    }

    fn create(&self) -> io::Result<OwnedHandle> {
        let name = self.name();
        let mut acl_buffer = [0u32; 64];
        let acl = acl_buffer.as_mut_ptr().cast::<ACL>();
        let mut sd = SECURITY_DESCRIPTOR::default();
        let descriptor = PSECURITY_DESCRIPTOR((&mut sd as *mut SECURITY_DESCRIPTOR).cast());
        // SAFETY: the absolute descriptor, ACL and SID remain live through
        // CreateNamedPipeW, which copies the descriptor into the kernel.
        unsafe {
            InitializeAcl(acl, size_of_val(&acl_buffer) as u32, ACL_REVISION)?;
            AddAccessAllowedAce(
                acl,
                ACL_REVISION,
                CLIENT_ACCESS,
                PSID(self.logon.as_ptr().cast_mut().cast()),
            )?;
            InitializeSecurityDescriptor(descriptor, 1)?;
            SetSecurityDescriptorDacl(descriptor, true, Some(acl), false)?;
            SetSecurityDescriptorControl(descriptor, SE_DACL_PROTECTED, SE_DACL_PROTECTED)?;
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor.0,
                bInheritHandle: false.into(),
            };
            let h = CreateNamedPipeW(
                PCWSTR(name.as_ptr()),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                PIPE_REJECT_REMOTE_CLIENTS,
                1,
                MAX_FRAME as u32,
                MAX_FRAME as u32,
                0,
                &attributes,
            );
            if h.is_invalid() {
                return Err(io::Error::last_os_error());
            }
            Ok(OwnedHandle::from_raw_handle(h.0))
        }
    }

    fn verify_peer(&self, pipe: HANDLE, server: bool) -> io::Result<OwnedHandle> {
        let mut pid = 0;
        // SAFETY: hold the opened peer until the transaction finishes.
        unsafe {
            if server {
                GetNamedPipeClientProcessId(pipe, &mut pid).ok()?;
            } else {
                GetNamedPipeServerProcessId(pipe, &mut pid).ok()?;
            }
            let h = OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                false,
                pid,
            )?;
            let peer = OwnedHandle::from_raw_handle(h.0);
            if Self::read(h)? != *self || WaitForSingleObject(h, 0) != WAIT_TIMEOUT {
                return Err(denied());
            }
            Ok(peer)
        }
    }
}

fn remaining(deadline: Instant) -> io::Result<u32> {
    let ms = deadline
        .saturating_duration_since(Instant::now())
        .as_millis();
    if ms == 0 {
        return Err(ErrorKind::TimedOut.into());
    }
    Ok(ms as u32)
}

fn operation(
    pipe: HANDLE,
    wait_ms: u32,
    start: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
) -> io::Result<usize> {
    // SAFETY: every operation owns a fresh event and the stack storage stays
    // live until completion, including the cancellation race on timeout.
    unsafe {
        let event = OwnedHandle::from_raw_handle(CreateEventW(None, true, false, None)?.0);
        let mut ov = OVERLAPPED {
            hEvent: raw(&event),
            ..Default::default()
        };
        let ptr = &raw mut ov;
        if let Err(err) = start(ptr) {
            if err.code() == ERROR_PIPE_CONNECTED.to_hresult() {
                return Ok(0);
            }
            if err.code() != ERROR_IO_PENDING.to_hresult() {
                return Err(err.into());
            }
        }
        let mut n = 0;
        if let Err(err) = GetOverlappedResultEx(pipe, ptr, &mut n, wait_ms, false) {
            let _ = CancelIoEx(pipe, Some(ptr));
            let _ = GetOverlappedResult(pipe, ptr, &mut n, true);
            if err.code() == windows::core::HRESULT::from_win32(WAIT_TIMEOUT.0) {
                return Err(ErrorKind::TimedOut.into());
            }
            return Err(err.into());
        }
        Ok(n as usize)
    }
}

struct Connection {
    pipe: HANDLE,
    deadline: Instant,
    peer: OwnedHandle,
}

impl Connection {
    fn read(&self, mut buf: &mut [u8]) -> io::Result<()> {
        while !buf.is_empty() {
            let n = operation(self.pipe, remaining(self.deadline)?, |ov| unsafe {
                ReadFile(self.pipe, Some(buf), None, Some(ov))
            })?;
            if n == 0 {
                return Err(ErrorKind::UnexpectedEof.into());
            }
            buf = &mut buf[n..];
        }
        Ok(())
    }

    fn write(&self, mut buf: &[u8]) -> io::Result<()> {
        if unsafe { WaitForSingleObject(raw(&self.peer), 0) } != WAIT_TIMEOUT {
            return Err(denied());
        }
        while !buf.is_empty() {
            let n = operation(self.pipe, remaining(self.deadline)?, |ov| unsafe {
                WriteFile(self.pipe, Some(buf), None, Some(ov))
            })?;
            if n == 0 {
                return Err(ErrorKind::WriteZero.into());
            }
            buf = &buf[n..];
        }
        Ok(())
    }

    fn receive(&self) -> io::Result<Zeroizing<Vec<u8>>> {
        let mut header = [0; 4];
        self.read(&mut header)?;
        let len = u32::from_le_bytes(header) as usize;
        check_len(len)?;
        let mut data = Zeroizing::new(vec![0; len]);
        self.read(&mut data)?;
        Ok(data)
    }

    fn send(&self, data: &[u8]) -> io::Result<()> {
        check_len(data.len())?;
        self.write(&(data.len() as u32).to_le_bytes())?;
        self.write(data)
    }
}

fn check_len(size: usize) -> io::Result<()> {
    if !(1..=MAX_FRAME).contains(&size) {
        return Err(ErrorKind::InvalidData.into());
    }
    Ok(())
}

fn serve(pipe: HANDLE, identity: &Identity, handler: fn(&[u8]) -> Vec<u8>) -> io::Result<()> {
    let conn = Connection {
        pipe,
        deadline: Instant::now() + TIMEOUT,
        peer: identity.verify_peer(pipe, true)?,
    };
    let request = conn.receive()?;
    let response = Zeroizing::new(handler(&request));
    conn.send(&response)?;
    // DisconnectNamedPipe discards unread data. A final client byte confirms
    // receipt without a potentially unbounded FlushFileBuffers call.
    conn.read(&mut [0])
}

/// Binds synchronously, then serves one client at a time off the UI thread.
/// The handler must be bounded and must not wait for interactive input.
pub(super) fn listen(handler: fn(&[u8]) -> Vec<u8>) -> io::Result<()> {
    let mut worker = WORKER
        .lock()
        .map_err(|_| io::Error::from(ErrorKind::Other))?;
    if worker.as_ref().is_some_and(|thread| !thread.is_finished()) {
        return Ok(());
    }
    let identity = Identity::read(unsafe { GetCurrentProcess() })?;
    let listener = identity.create()?;
    *worker = Some(
        thread::Builder::new()
            .name("cockpit-local-ipc".into())
            .spawn(move || {
                let pipe = raw(&listener);
                loop {
                    let connected = operation(pipe, INFINITE, |ov| unsafe {
                        ConnectNamedPipe(pipe, ov).ok()
                    });
                    if connected.is_ok() {
                        let _ = serve(pipe, &identity, handler);
                    }
                    unsafe {
                        let _ = DisconnectNamedPipe(pipe);
                    }
                    if connected.is_err() {
                        thread::sleep(Duration::from_millis(25));
                    }
                }
            })?,
    );
    Ok(())
}

pub(super) fn exchange(request: &[u8]) -> io::Result<Vec<u8>> {
    check_len(request.len())?;
    let deadline = Instant::now() + TIMEOUT;
    let identity = Identity::read(unsafe { GetCurrentProcess() })?;
    let name = identity.name();
    let client = loop {
        remaining(deadline)?;
        // SAFETY: name is NUL-terminated. Restrict the server to identification.
        let result = unsafe {
            CreateFileW(
                PCWSTR(name.as_ptr()),
                CLIENT_ACCESS,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                None,
            )
        };
        match result {
            Ok(h) => break unsafe { OwnedHandle::from_raw_handle(h.0) },
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() => {
                thread::sleep(Duration::from_millis(15))
            }
            Err(e) => return Err(e.into()),
        }
    };
    let pipe = raw(&client);
    let conn = Connection {
        pipe,
        deadline,
        peer: identity.verify_peer(pipe, false)?,
    };
    conn.send(request)?;
    let mut data = conn.receive()?;
    conn.write(&[1])?;
    Ok(std::mem::take(&mut *data))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_round_trip_and_recovery() {
        fn reply(data: &[u8]) -> Vec<u8> {
            match data {
                b"ping" => b"pong".to_vec(),
                b"oversized" => vec![0; MAX_FRAME + 1],
                _ => data.to_vec(),
            }
        }

        listen(reply).unwrap();
        listen(|_| Vec::new()).unwrap();
        let identity = Identity::read(unsafe { GetCurrentProcess() }).unwrap();
        assert!(identity.create().is_err());
        let limit = vec![17; MAX_FRAME];
        assert_eq!(exchange(&limit).unwrap(), limit);
        assert!(exchange(&[]).is_err());
        assert!(exchange(&vec![0; MAX_FRAME + 1]).is_err());
        assert!(exchange(b"oversized").is_err());
        assert_eq!(exchange(b"ping").unwrap(), b"pong");
    }
}
