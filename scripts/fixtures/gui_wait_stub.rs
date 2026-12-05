// GUI-subsystem stub (no console window, `#![windows_subsystem = "windows"]`)
// standing in for Cockpit's cockpit.exe in terminal-follow tests. It mimics
// run_from_terminal: attaches to the parent console, reads the encoded
// LaunchRequest passed by the generated profile hook, logs the call, and
// exits 9 when the decoded request contains the "fail-me" marker (so tests
// can cover non-zero exit codes). Contains no credentials.
#![windows_subsystem = "windows"]
use std::io::Write;
use std::time::{Duration, Instant};

fn b64url_decode(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut acc: u32 = 0;
    let mut bits = 0u32;
    for ch in input.chars() {
        let v = match ch {
            'A'..='Z' => ch as u32 - 'A' as u32,
            'a'..='z' => ch as u32 - 'a' as u32 + 26,
            '0'..='9' => ch as u32 - '0' as u32 + 52,
            '-' => 62,
            '_' => 63,
            '=' => break,
            _ => return None,
        };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xFF) as u8);
        }
    }
    Some(out)
}

fn main() {
    let start = Instant::now();
    let args: Vec<String> = std::env::args().collect();
    // usage: gui_wait_stub.exe <log-path> <payload...>
    let log_path = std::env::var("COCKPIT_GUI_STUB_LOG").ok().or_else(|| args.get(1).cloned());
    if let Some(log) = log_path {
        std::thread::sleep(Duration::from_millis(1200));
        // Accept both arg layouts: [.., "--cockpit-codebuddy-cli", encoded]
        // or [.., "--cockpit-codebuddy-cli encoded"].
        let encoded = args
            .iter()
            .skip(1)
            .position(|a| a == "--cockpit-codebuddy-cli")
            .and_then(|i| args.get(i + 2))
            .cloned()
            .or_else(|| {
                args.iter().skip(2).find_map(|a| {
                    a.split_once("--cockpit-codebuddy-cli ").map(|(_, r)| r.to_string())
                })
            });
        let failed = encoded
            .as_deref()
            .and_then(b64url_decode)
            .map(|d| String::from_utf8_lossy(&d).contains("fail-me"))
            .unwrap_or(false);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true).append(true).write(true).open(&log)
        {
            let _ = writeln!(
                f,
                "gui-stub elapsed_ms={} failed={} args={:?}",
                start.elapsed().as_millis(),
                failed,
                args.get(1..).unwrap_or(&[])
            );
        }
        if failed {
            std::process::exit(9);
        }
    }
    std::process::exit(0);
}
