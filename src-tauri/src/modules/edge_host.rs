//! Edge native messaging entry point. Do not initialize the desktop UI or log
//! native messages. Browser stdout is reserved exclusively for framed replies.
use serde_json::{json, Value};
use std::io::{self, Read, Write};

#[cfg(windows)]
#[path = "edge_pipe.rs"]
mod pipe;
#[cfg(windows)]
#[path = "edge_session.rs"]
mod session;
#[cfg(windows)]
#[path = "edge_stdio.rs"]
mod stdio;
#[cfg(windows)]
pub(crate) use session::{arm, missed_connection, revoke};

const HOST: &str = "tools.cockpit.edge";
const ORIGIN: &str = "chrome-extension://dmmiammlogakijjligamlkondmoipiab/";
const LIMIT: usize = 4096;

fn reply(request: &Value) -> Value {
    match request["action"].as_str() {
        Some("status") => json!({"ok":true,"protocol":2,"version":env!("CARGO_PKG_VERSION")}),
        _ => json!({"ok":false,"error":"unsupported"}),
    }
}

fn serve(mut input: impl Read, mut output: impl Write) -> io::Result<()> {
    #[cfg(windows)]
    let mut port = None;
    loop {
        let mut size = [0u8; 4];
        if input.read(&mut size[..1])? == 0 {
            return Ok(());
        }
        input.read_exact(&mut size[1..])?;
        let length = u32::from_le_bytes(size) as usize;
        if length == 0 || length > LIMIT {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut bytes = vec![0; length];
        input.read_exact(&mut bytes)?;
        let request: Value =
            serde_json::from_slice(&bytes).map_err(|_| io::ErrorKind::InvalidData)?;
        let fallback =
            || serde_json::to_vec(&reply(&request)).map_err(|_| io::ErrorKind::InvalidData);
        #[cfg(windows)]
        let response =
            zeroize::Zeroizing::new(match serde_json::from_slice::<session::Request>(&bytes) {
                Ok(message) => port.get_or_insert_with(session::Port::new).send(message),
                Err(_) => fallback()?,
            });
        #[cfg(not(windows))]
        let response = fallback()?;
        output.write_all(&(response.len() as u32).to_le_bytes())?;
        output.write_all(&response)?;
        output.flush()?;
    }
}

#[cfg(windows)]
pub fn try_run() -> Option<i32> {
    let argument = std::env::args_os().nth(1)?.into_string().ok()?;
    if !argument.starts_with("chrome-extension://") {
        return None;
    }
    if argument != ORIGIN {
        return Some(2);
    }
    let Ok(_browser) = stdio::verify() else {
        return Some(2);
    };
    Some(if serve(io::stdin().lock(), io::stdout().lock()).is_ok() {
        0
    } else {
        1
    })
}

#[cfg(windows)]
fn register() -> Result<(), String> {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    let executable = std::env::current_exe().map_err(|_| "path")?;
    let folder = dirs::data_local_dir()
        .ok_or("path")?
        .join("Cockpit Tools")
        .join("EdgeHost");
    std::fs::create_dir_all(&folder).map_err(|_| "folder")?;
    let manifest = folder.join("tools.cockpit.edge.json");
    let content = json!({
        "name": HOST,
        "description": "Cockpit Tools for Microsoft Edge",
        "path": executable.to_str().ok_or("path")?,
        "type": "stdio",
        "allowed_origins": [ORIGIN],
    });
    std::fs::write(&manifest, content.to_string()).map_err(|_| "manifest")?;
    let root = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = root
        .create_subkey(format!(
            r"Software\Microsoft\Edge\NativeMessagingHosts\{HOST}"
        ))
        .map_err(|_| "registry")?;
    key.set_value("", &manifest.to_str().ok_or("path")?)
        .map_err(|_| "registry".to_owned())
}

#[tauri::command]
pub fn configure_edge_host(window: tauri::Window) -> Result<bool, String> {
    if window.label() != "main" {
        return Err("window".into());
    }
    #[cfg(windows)]
    {
        register()?;
        // Only the fixed management page is permitted. No caller-supplied URL.
        let page = url::Url::parse("edge://extensions/").map_err(|_| "url")?;
        Ok(super::authorization_browser::open_browser("edge", &page).is_ok())
    }
    #[cfg(not(windows))]
    {
        Err("unsupported".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(data: &[u8]) -> Vec<u8> {
        let mut out = (data.len() as u32).to_le_bytes().to_vec();
        out.extend_from_slice(data);
        out
    }
    #[test]
    fn status_and_unknown_messages_are_bounded_and_never_echo_input() {
        let mut data = frame(br#"{"action":"status"}"#);
        data.extend(frame(br#"{"action":"other","test":"do-not-echo"}"#));
        let mut result = Vec::new();
        serve(data.as_slice(), &mut result).unwrap();
        let mut expected = frame(reply(&json!({"action":"status"})).to_string().as_bytes());
        expected.extend(frame(
            json!({"ok":false,"error":"unsupported"})
                .to_string()
                .as_bytes(),
        ));
        assert_eq!(result, expected);
    }
    #[test]
    fn invalid_lengths_and_truncated_frames_produce_no_output() {
        for input in [
            vec![0; 4],
            vec![255; 4],
            vec![2, 0, 0, 0, 1],
            vec![4, 0],
            frame(b"invalid"),
        ] {
            let mut result = Vec::new();
            assert!(serve(input.as_slice(), &mut result).is_err());
            assert!(result.is_empty());
        }
    }
}
