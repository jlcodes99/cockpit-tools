use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAX_ASAR_HEADER_BYTES: u32 = 4 * 1024 * 1024;
const MAX_PACKAGE_JSON_BYTES: u64 = 64 * 1024;

pub(super) fn desktop_version_from_asar(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let mut prefix = [0; 16];
    file.read_exact(&mut prefix).ok()?;
    let word = |start| u32::from_le_bytes(prefix[start..start + 4].try_into().unwrap());
    // Electron ASAR stores two Chromium Pickles, followed by packed file data.
    let header_size = word(4);
    let header_payload_size = word(8);
    let json_size = word(12);
    let data_start = 8 + u64::from(header_size);
    if word(0) != 4
        || header_size > MAX_ASAR_HEADER_BYTES
        || header_payload_size.checked_add(4)? != header_size
        || json_size.checked_add(4)? > header_payload_size
        || data_start > length
    {
        return None;
    }

    let mut header = vec![0; json_size as usize];
    file.read_exact(&mut header).ok()?;
    let metadata: serde_json::Value = serde_json::from_slice(&header).ok()?;
    let entry = metadata.get("files")?.get("package.json")?;
    let size = entry.get("size")?.as_u64()?;
    let offset = entry.get("offset")?.as_str()?.parse::<u64>().ok()?;
    let start = data_start.checked_add(offset)?;
    if size > MAX_PACKAGE_JSON_BYTES || start.checked_add(size)? > length {
        return None;
    }

    file.seek(SeekFrom::Start(start)).ok()?;
    let mut package = vec![0; size as usize];
    file.read_exact(&mut package).ok()?;
    let package: serde_json::Value = serde_json::from_slice(&package).ok()?;
    let name = package
        .get("productName")
        .or_else(|| package.get("name"))?
        .as_str()?;
    if !name.eq_ignore_ascii_case("Antigravity") {
        return None;
    }

    let version = package.get("version")?.as_str()?.trim();
    (!version.is_empty()).then(|| version.to_owned())
}
