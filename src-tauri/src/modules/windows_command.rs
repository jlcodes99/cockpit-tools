//! Shared Win32 argument quoting and environment encoding for native launchers.
use std::{
    collections::BTreeMap,
    ffi::{OsStr, OsString},
    io,
    os::windows::ffi::OsStrExt,
    process::Command,
};

pub(super) fn wide(name: &OsStr) -> Vec<u16> {
    name.encode_wide().chain(Some(0)).collect()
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

pub(super) fn command_line(
    binary: &OsStr,
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> io::Result<Vec<u16>> {
    let mut command_line = Vec::new();
    append_quoted_arg(&mut command_line, binary);
    for arg in args {
        command_line.push(b' ' as u16);
        append_quoted_arg(&mut command_line, arg.as_ref());
    }
    if command_line.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    command_line.push(0);
    Ok(command_line)
}

// Command::get_envs exposes only changes. Merge the caller's ASCII overrides
// case-insensitively so a removed credential cannot survive under a different case.
pub(super) fn environment(command: &Command) -> io::Result<Vec<u16>> {
    let key = |name: &OsStr| {
        let mut key = name.to_owned();
        key.make_ascii_uppercase();
        key
    };
    let mut vars: BTreeMap<OsString, _> = std::env::vars_os()
        .map(|(name, value)| (key(&name), (name, value)))
        .collect();
    for (name, value) in command.get_envs() {
        if let Some(value) = value {
            vars.insert(key(name), (name.to_owned(), value.to_owned()));
        } else {
            vars.remove(&key(name));
        }
    }
    let mut block = Vec::new();
    for (name, value) in vars.into_values() {
        let start = block.len();
        block.extend(name.encode_wide());
        block.push(b'=' as u16);
        block.extend(value.encode_wide());
        if block[start..].contains(&0) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        block.push(0);
    }
    if block.is_empty() {
        block.push(0);
    }
    block.push(0);
    Ok(block)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_empty_arguments_unicode_trailing_slashes_and_embedded_quotes() {
        let exe = OsStr::new(r"C:\测试 App\Client.exe");
        let line = command_line(exe, ["", r"C:\user data\", r#"a"b"#]).unwrap();
        assert_eq!(
            String::from_utf16(&line).unwrap(),
            concat!(
                r#""C:\测试 App\Client.exe" "" "C:\user data\\" "a\"b""#,
                "\0"
            )
        );
        assert!(command_line(exe, ["a\0b"]).is_err());
    }

    #[test]
    fn environment_applies_removals_and_overrides_case_insensitively() {
        let mut command = Command::new("client.exe");
        command
            .env_remove("pAtH")
            .env("CODEX_HOME", r"D:\测试 账号");
        let block = environment(&command).unwrap();
        assert!(block.ends_with(&[0, 0]));
        let vars: Vec<_> = block
            .split(|&c| c == 0)
            .map(String::from_utf16_lossy)
            .collect();
        assert!(!vars
            .iter()
            .any(|s| s.to_ascii_uppercase().starts_with("PATH=")));
        assert!(vars.iter().any(|s| s == r"CODEX_HOME=D:\测试 账号"));
        command.env("CODEX_HOME", "invalid\0value");
        assert!(environment(&command).is_err());
    }
}
