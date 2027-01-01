use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

const MAX_ASAR_HEADER_BYTES: u32 = 4 * 1024 * 1024;
const MAX_PACKAGE_JSON_BYTES: u64 = 64 * 1024;

pub(super) fn desktop_version_from_asar(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    desktop_version_from_asar_reader(&mut file, length)
}

fn desktop_version_from_asar_reader<R: Read>(reader: &mut R, max_length: u64) -> Option<String> {
    let mut prefix = [0; 16];
    reader.read_exact(&mut prefix).ok()?;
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
        || data_start > max_length
    {
        return None;
    }

    let mut header = vec![0; json_size as usize];
    reader.read_exact(&mut header).ok()?;
    let header_end = 16u64.checked_add(u64::from(json_size))?;
    let metadata: serde_json::Value = serde_json::from_slice(&header).ok()?;
    let entry = metadata.get("files")?.get("package.json")?;
    let size = entry.get("size")?.as_u64()?;
    let offset = entry.get("offset")?.as_str()?.parse::<u64>().ok()?;
    let start = data_start.checked_add(offset)?;
    if size > MAX_PACKAGE_JSON_BYTES || start < header_end || start.checked_add(size)? > max_length {
        return None;
    }

    let skip = start - header_end;
    if skip > 0 && io::copy(&mut reader.by_ref().take(skip), &mut io::sink()).ok()? != skip {
        return None;
    }

    let mut package = vec![0; size as usize];
    reader.read_exact(&mut package).ok()?;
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

fn elf_end_offset_from_header(header: &[u8]) -> Option<u64> {
    if header.len() < 64 || &header[0..4] != b"\x7fELF" || header[5] != 1 {
        return None;
    }
    let (e_shoff, sh_meta) = match header[4] {
        2 => (u64::from_le_bytes(header[40..48].try_into().ok()?), 58),
        1 => (u64::from(u32::from_le_bytes(header[32..36].try_into().ok()?)), 46),
        _ => return None,
    };
    let e_shentsize = u64::from(u16::from_le_bytes(header[sh_meta..sh_meta + 2].try_into().ok()?));
    let e_shnum = u64::from(u16::from_le_bytes(header[sh_meta + 2..sh_meta + 4].try_into().ok()?));
    let end = e_shoff.checked_add(e_shentsize.checked_mul(e_shnum)?)?;
    (end > 0).then_some(end)
}

fn elf_squashfs_offset(path: &Path) -> Option<u64> {
    if !path.is_file() {
        return None;
    }
    let mut file = File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let mut header = [0u8; 64];
    file.read_exact(&mut header).ok()?;
    let offset = elf_end_offset_from_header(&header)?;
    if offset.checked_add(4)? > length {
        return None;
    }
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut magic = [0u8; 4];
    file.read_exact(&mut magic).ok()?;
    (&magic == b"hsqs").then_some(offset)
}

pub(crate) fn is_appimage_file(path: &Path) -> bool {
    elf_squashfs_offset(path).is_some()
}

#[cfg(target_os = "linux")]
pub(crate) fn desktop_version_from_appimage(path: &Path) -> Option<String> {
    use backhand::{FilesystemReader, InnerNode};
    use std::io::BufReader;

    let offset = elf_squashfs_offset(path)?;
    let file = File::open(path).ok()?;
    let filesystem = FilesystemReader::from_reader_with_offset(BufReader::new(file), offset).ok()?;
    let version = filesystem.files().find_map(|node| {
        if node.fullpath.to_string_lossy().trim_start_matches('/') != "resources/app.asar" {
            return None;
        }
        let InnerNode::File(squashfs_file) = &node.inner else {
            return None;
        };
        let mut reader = filesystem.file(squashfs_file).reader();
        desktop_version_from_asar_reader(&mut reader, squashfs_file.file_len() as u64)
    });
    version
}

#[cfg(not(target_os = "linux"))]
#[allow(dead_code)]
pub(crate) fn desktop_version_from_appimage(_path: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn build_synthetic_asar(prefix_bytes: &[u8], package_json: &str) -> Vec<u8> {
        let header_json = format!(
            r#"{{"files":{{"package.json":{{"size":{},"offset":"{}"}}}}}}"#,
            package_json.len(),
            prefix_bytes.len()
        );
        let json_bytes = header_json.as_bytes();
        let pad = (4 - (json_bytes.len() % 4)) % 4;
        let payload = 4u32 + json_bytes.len() as u32 + pad as u32;
        let mut buf = Vec::new();
        for word in [4u32, 4 + payload, payload, json_bytes.len() as u32] {
            buf.extend_from_slice(&word.to_le_bytes());
        }
        buf.extend_from_slice(json_bytes);
        buf.resize(buf.len() + pad, 0);
        buf.extend_from_slice(prefix_bytes);
        buf.extend_from_slice(package_json.as_bytes());
        buf
    }

    #[test]
    fn reads_valid_antigravity_version_and_rejects_invalid_asar() {
        let ok = build_synthetic_asar(
            b"ignored",
            r#"{"name":"antigravity","productName":"Antigravity","version":"2.43.1"}"#,
        );
        assert_eq!(
            desktop_version_from_asar_reader(&mut Cursor::new(&ok), ok.len() as u64).as_deref(),
            Some("2.43.1")
        );
        let wrong = build_synthetic_asar(b"", r#"{"name":"other","version":"9.9.9"}"#);
        assert_eq!(
            desktop_version_from_asar_reader(&mut Cursor::new(&wrong), wrong.len() as u64),
            None
        );
        assert_eq!(desktop_version_from_asar_reader(&mut Cursor::new(&wrong[..10]), 10), None);
    }

    #[test]
    fn detects_elf_offsets_and_appimage_magic() {
        let mut elf64 = [0u8; 64];
        elf64[0..4].copy_from_slice(b"\x7fELF");
        elf64[4] = 2;
        elf64[5] = 1;
        elf64[40..48].copy_from_slice(&186_000u64.to_le_bytes());
        elf64[58..60].copy_from_slice(&64u16.to_le_bytes());
        elf64[60..62].copy_from_slice(&37u16.to_le_bytes());
        assert_eq!(elf_end_offset_from_header(&elf64), Some(188_368));

        let mut elf32 = [0u8; 64];
        elf32[0..4].copy_from_slice(b"\x7fELF");
        elf32[4] = 1;
        elf32[5] = 1;
        elf32[32..36].copy_from_slice(&128u32.to_le_bytes());
        elf32[46..48].copy_from_slice(&40u16.to_le_bytes());
        elf32[48..50].copy_from_slice(&4u16.to_le_bytes());
        assert_eq!(elf_end_offset_from_header(&elf32), Some(288));

        let dir = tempfile::tempdir().unwrap();
        let appimage = dir.path().join("renamed-appimage");
        let mut data = vec![0u8; 128];
        data[0..4].copy_from_slice(b"\x7fELF");
        data[4] = 2;
        data[5] = 1;
        data[40..48].copy_from_slice(&64u64.to_le_bytes());
        data[58..60].copy_from_slice(&64u16.to_le_bytes());
        data[60..62].copy_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(b"hsqs");
        std::fs::write(&appimage, &data).unwrap();
        assert_eq!(elf_squashfs_offset(&appimage), Some(128));
        assert!(is_appimage_file(&appimage));

        data[128..132].copy_from_slice(b"nope");
        std::fs::write(&appimage, &data).unwrap();
        assert!(!is_appimage_file(&appimage));
    }
}
