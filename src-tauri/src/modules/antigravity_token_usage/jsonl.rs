use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Take};
use std::path::Path;

pub(super) const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;

pub(super) struct JsonlLine<'a> {
    pub text: Option<&'a str>,
    pub bytes: u64,
    pub terminated: bool,
}

pub(super) struct JsonlReader<R> {
    reader: R,
    line: Vec<u8>,
}

impl JsonlReader<BufReader<Take<File>>> {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let len = file.metadata()?.len();
        Ok(Self::new(BufReader::new(file.take(len))))
    }
}

impl<R: BufRead> JsonlReader<R> {
    pub fn new(reader: R) -> Self {
        Self {
            reader,
            line: Vec::new(),
        }
    }

    pub fn next_line(&mut self) -> io::Result<Option<JsonlLine<'_>>> {
        self.line.clear();
        let mut bytes = 0u64;
        let mut oversized = false;
        let terminated = loop {
            let available = self.reader.fill_buf()?;
            if available.is_empty() {
                break false;
            }
            let newline = available.iter().position(|byte| *byte == b'\n');
            let len = newline.map_or(available.len(), |index| index + 1);
            let content_len = newline.unwrap_or(len);
            if !oversized && self.line.len() + content_len <= MAX_LINE_BYTES {
                self.line.extend_from_slice(&available[..content_len]);
            } else {
                oversized = true;
            }
            bytes = bytes.saturating_add(len as u64);
            self.reader.consume(len);
            if newline.is_some() {
                break true;
            }
        };
        if bytes == 0 {
            return Ok(None);
        }

        let text = if oversized {
            None
        } else {
            std::str::from_utf8(&self.line).ok()
        };
        Ok(Some(JsonlLine {
            text,
            bytes,
            terminated,
        }))
    }
}
