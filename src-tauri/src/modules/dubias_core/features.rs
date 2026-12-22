//! Number parsing and the feature blocks (`fingerprint-core.js`, `positional.ts`).

use std::sync::LazyLock;

use regex::Regex;

const VALUE_MAX: u32 = 355;
pub(crate) use super::numeric::{hellinger_feature, ordered_block_feature, positional_features};

static LETTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{L}").expect("valid regex"));

/// The value of an ASCII digit run, or `None` when it is outside 1..=355.
fn value(digits: &str) -> Option<u32> {
    let digits = digits.trim_start_matches('0');
    if digits.len() > 3 {
        return None;
    }
    let value = digits
        .bytes()
        .fold(0, |value, digit| value * 10 + u32::from(digit - b'0'));
    (1..=VALUE_MAX).contains(&value).then_some(value)
}

/// Byte ranges of the ASCII digit runs in `text`.
fn digit_runs(text: &str) -> impl Iterator<Item = (usize, usize)> + '_ {
    let bytes = text.as_bytes();
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < bytes.len() && !bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == bytes.len() {
            return None;
        }
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        Some((start, i))
    })
}

/// The numbers 1 to 355 of the longest run in a reply; letters between numbers split runs.
pub fn parse_numbers(text: &str) -> Vec<u32> {
    let mut best = Vec::new();
    let mut current = Vec::new();
    let mut previous_end = 0;
    for (start, end) in digit_runs(text) {
        if !current.is_empty() && LETTER.is_match(&text[previous_end..start]) {
            if current.len() > best.len() {
                best = std::mem::take(&mut current);
            } else {
                current.clear();
            }
        }
        if let Some(value) = value(&text[start..end]) {
            current.push(value);
        }
        previous_end = end;
    }
    if current.len() > best.len() {
        current
    } else {
        best
    }
}

/// Matches of `-?[0-9]+` whose value is below 1 or above 355.
pub(crate) fn raw_out_of_range_count(text: &str) -> usize {
    let bytes = text.as_bytes();
    digit_runs(text)
        .filter(|&(start, end)| {
            (start > 0 && bytes[start - 1] == b'-') || value(&text[start..end]).is_none()
        })
        .count()
}

pub(crate) fn minimum_numbers(expected: u64) -> u64 {
    80.max((expected as f64 * 0.55).ceil() as u64)
}

/// The part of an answer that enters the fingerprint: its first `expected` valid numbers.
/// Enrollment cuts reference answers the same way.
pub(crate) fn requested_numbers(numbers: &[u32], expected: u64) -> &[u32] {
    if expected > 0 && numbers.len() as u64 > expected {
        &numbers[..expected as usize]
    } else {
        numbers
    }
}

/// Streaming counterpart of parse_numbers. A digit run only commits at a delimiter.
#[derive(Default)]
pub(crate) struct NumberCounter {
    current: usize,
    best: usize,
    pending: u32,
    separated: bool,
}
impl NumberCounter {
    pub fn push(&mut self, delta: &str) -> usize {
        for c in delta.chars() {
            if c.is_ascii_digit() {
                if self.separated {
                    self.current = 0;
                    self.separated = false;
                }
                self.pending = (self.pending * 10 + (c as u32 - 48)).min(VALUE_MAX + 1);
            } else {
                if (1..=VALUE_MAX).contains(&self.pending) {
                    self.current += 1;
                    self.best = self.best.max(self.current);
                }
                self.pending = 0;
                if !c.is_ascii() {
                    self.separated |= LETTER.is_match(c.encode_utf8(&mut [0; 4]));
                } else {
                    self.separated |= c.is_ascii_alphabetic();
                }
            }
        }
        self.best
    }
}
