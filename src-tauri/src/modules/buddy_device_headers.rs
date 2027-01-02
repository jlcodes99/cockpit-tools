//! Device-bound auth headers matching the official WorkBuddy / CodeBuddy CN desktop clients.
//!
//! The official client calls `POST /v2/plugin/auth/state?platform=ide` with
//! `deviceReportHeaders()` (`X-Device-Id`, `X-Channel-Device-Id`, `X-Device-Name`,
//! `X-Client-Platform`, `X-Client-Version`, `X-Client-Product`). The server binds
//! that device id into the issued JWT (`device_id` claim). IDE endpoints on
//! `copilot.tencent.com` require a device-bound session; tokens minted without
//! these headers (plain web OAuth) pass billing queries but immediately 401 on
//! chat / msg-center.

use sha2::{Digest, Sha256};

const VIRTUAL_MAC_PREFIXES: &[&str] = &[
    "00:00:00", "ff:ff:ff", "ac:de:48", "00:50:56", "00:0c:29", "00:05:69",
    "00:03:ff", "00:1c:42", "08:00:27",
];

fn is_virtual_mac(mac: &str) -> bool {
    VIRTUAL_MAC_PREFIXES
        .iter()
        .any(|prefix| mac.starts_with(prefix))
}

fn mac_to_device_id(mac: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(mac.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{:02x}", byte));
    }
    out
}

#[cfg(windows)]
fn primary_mac() -> Option<String> {
    use windows::Win32::NetworkManagement::IpHelper::{GetAdaptersInfo, IP_ADAPTER_INFO};

    let mut size = 0u32;
    unsafe {
        // First call returns ERROR_BUFFER_OVERFLOW (111) and the required size.
        let _ = GetAdaptersInfo(None, &mut size);
    }
    if size == 0 {
        return None;
    }
    let mut buffer = vec![0u8; size as usize];
    let mut current = buffer.as_mut_ptr() as *mut IP_ADAPTER_INFO;
    unsafe {
        if GetAdaptersInfo(Some(current), &mut size) != 0 {
            return None;
        }
    }
    while !current.is_null() {
        let adapter = unsafe { &*current };
        // Match Node's os.networkInterfaces(): only adapters with an IP address.
        if adapter.AddressLength == 6 && adapter.IpAddressList.IpAddress.String[0] != 0 {
            let bytes = &adapter.Address[..6];
            let mac = format!(
                "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5]
            );
            if !is_virtual_mac(&mac) {
                return Some(mac);
            }
        }
        current = adapter.Next;
    }
    None
}

#[cfg(not(windows))]
fn primary_mac() -> Option<String> {
    let networks = sysinfo::Networks::new_with_refreshed_list();
    let mut candidates: Vec<String> = networks
        .iter()
        .filter(|(_, net)| !net.ip_networks().is_empty())
        .map(|(_, net)| net.mac_address().to_string())
        .filter(|mac| !is_virtual_mac(mac))
        .collect();
    candidates.sort();
    candidates.into_iter().next()
}

pub(crate) fn device_id() -> Option<String> {
    primary_mac().map(|mac| mac_to_device_id(&mac))
}

fn printable_ascii(value: &str, max_len: usize) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.len() > max_len || !trimmed.chars().all(|c| (' '..='~').contains(&c)) {
        return None;
    }
    Some(trimmed.to_string())
}

/// Headers to add to OAuth `auth/state` and `auth/token` requests.
pub(crate) fn auth_device_headers(version: Option<&str>, product: Option<&str>) -> Vec<(String, String)> {
    let mut headers = Vec::new();
    let platform = if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    headers.push(("X-Client-Platform".to_string(), platform.to_string()));
    if let Some(id) = device_id() {
        headers.push(("X-Device-Id".to_string(), id.clone()));
        headers.push(("X-Channel-Device-Id".to_string(), id));
    }
    if let Some(name) = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .ok()
        .and_then(|v| printable_ascii(&v, 64))
    {
        headers.push(("X-Device-Name".to_string(), urlencoding::encode(&name).into_owned()));
    }
    if let Some(version) = version.and_then(|v| printable_ascii(v, 64)) {
        headers.push(("X-Client-Version".to_string(), version));
    }
    if let Some(product) = product.and_then(|v| printable_ascii(v, 128)) {
        headers.push(("X-Client-Product".to_string(), product));
    }
    headers
}

pub(crate) fn attach_auth_device_headers(
    mut request: reqwest::RequestBuilder,
    version: Option<&str>,
    product: Option<&str>,
) -> reqwest::RequestBuilder {
    for (key, value) in auth_device_headers(version, product) {
        request = request.header(key, value);
    }
    request
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_id_is_a_stable_sha256_hex_of_the_non_virtual_mac() {
        let first = device_id();
        assert_eq!(first, device_id());
        if let Some(id) = first {
            assert_eq!(id.len(), 64);
            assert!(id.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        }
        assert_eq!(
            mac_to_device_id("04:7c:16:80:bd:77"),
            "63529c51509564dbd8b1ed772bad0180868a9c339833408fb8ef7c43679539f6"
        );
    }

    #[test]
    fn virtual_macs_are_excluded() {
        assert!(is_virtual_mac("00:50:56:c0:00:01"));
        assert!(is_virtual_mac("00:00:00:00:00:00"));
        assert!(!is_virtual_mac("04:7c:16:80:bd:77"));
    }

    #[test]
    fn auth_device_headers_always_include_client_platform() {
        let headers = auth_device_headers(Some("5.1.1"), Some("CodeBuddy CN"));
        assert!(headers.iter().any(|(k, v)| k == "X-Client-Platform" && !v.is_empty()));
        assert!(headers.iter().any(|(k, _)| k == "X-Device-Id") == device_id().is_some());
    }
}
