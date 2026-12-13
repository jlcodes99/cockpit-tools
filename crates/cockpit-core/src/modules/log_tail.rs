//! A log preview must be bounded even for a single newline-free response.
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
};

pub(super) const MAX_BYTES: u64 = 1024 * 1024;

pub fn read_log_tail_lines(
    file: &mut File,
    file_len: u64,
    line_limit: usize,
    minimum_offset: u64,
) -> Result<(String, bool), String> {
    if minimum_offset >= file_len {
        return Ok((String::new(), false));
    }
    let floor = minimum_offset.max(file_len.saturating_sub(MAX_BYTES));
    let mut start = floor;
    let mut pos = file_len;
    let mut newlines = 0;
    let mut buffer = [0u8; 8192];
    let mut truncated = floor > minimum_offset;
    'scan: while pos > floor {
        let len = (pos - floor).min(buffer.len() as u64) as usize;
        pos -= len as u64;
        file.seek(SeekFrom::Start(pos))
            .map_err(|e| format!("读取日志定位失败: {e}"))?;
        file.read_exact(&mut buffer[..len])
            .map_err(|e| format!("读取日志内容失败: {e}"))?;
        for idx in (0..len).rev() {
            if buffer[idx] != b'\n' || pos + idx as u64 + 1 == file_len {
                continue;
            }
            newlines += 1;
            if newlines >= line_limit.max(1) {
                start = pos + idx as u64 + 1;
                truncated = false;
                break 'scan;
            }
        }
    }
    file.seek(SeekFrom::Start(start))
        .map_err(|e| format!("读取日志定位失败: {e}"))?;
    let mut bytes = vec![0; (file_len - start) as usize];
    file.read_exact(&mut bytes)
        .map_err(|e| format!("读取日志内容失败: {e}"))?;
    if truncated {
        // A byte boundary can fall inside one UTF-8 code point.
        let partial = bytes
            .iter()
            .take(3)
            .take_while(|b| **b & 0xc0 == 0x80)
            .count();
        bytes.drain(..partial);
    }
    let mut content = String::from_utf8(bytes)
        .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned());
    // Invalid input can expand to multiple bytes per replacement character.
    if content.len() > MAX_BYTES as usize {
        let mut start = content.len() - MAX_BYTES as usize;
        while !content.is_char_boundary(start) {
            start += 1;
        }
        content.drain(..start);
        truncated = true;
    }
    Ok((content, truncated))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn read(input: &[u8], limit: usize, offset: u64) -> (String, bool) {
        let mut file = tempfile::tempfile().unwrap();
        file.write_all(input).unwrap();
        read_log_tail_lines(&mut file, input.len() as u64, limit, offset).unwrap()
    }
    #[test]
    fn log_tail_bounds_one_large_line_and_preserves_utf8() {
        let input = format!("{}尾部\n", "例".repeat(MAX_BYTES as usize));
        let (tail, limited) = read(input.as_bytes(), 200, 0);
        assert!(limited && tail.len() <= MAX_BYTES as usize && tail.ends_with("尾部\n"));
        assert!(!tail.contains('\u{fffd}'));
        let (invalid, limited) = read(&vec![0xff; MAX_BYTES as usize], 200, 0);
        assert!(limited && invalid.len() <= MAX_BYTES as usize);
    }
    #[test]
    fn log_tail_respects_clear_offset_and_both_final_newline_forms() {
        assert_eq!(read(b"one\ntwo\nthree", 2, 0), ("two\nthree".into(), false));
        assert_eq!(
            read(b"one\ntwo\nthree\n", 2, 0),
            ("two\nthree\n".into(), false)
        );
        assert_eq!(read(b"one\ntwo\nthree\n", 20, 8), ("three\n".into(), false));
        assert_eq!(read(b"one\n", 1, 4), (String::new(), false));
        let input = format!("{}\nend\n", "a".repeat(2 * MAX_BYTES as usize));
        assert_eq!(read(input.as_bytes(), 1, 0), ("end\n".into(), false));
    }
}
