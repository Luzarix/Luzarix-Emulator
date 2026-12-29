// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The end of a log, in whole lines, over both its parts (`luz_platform::log_file`), also of one that is being written:
//! what comes after the call began is not read.

use std::io;
use std::path::Path;

use luz_platform::log_file;

/// The end of a log.
#[derive(Debug, PartialEq, Eq)]
pub struct Tail {
    pub text: String,
    /// Bytes of the log before `text`.
    pub skipped: u64,
}

/// The last whole lines of the log `path` that fit into `limit` bytes. `growing`: somebody writes it, so a last line
/// without its end is left out; half a secret would not be recognised.
pub fn read(path: &Path, limit: u64, growing: bool) -> io::Result<Tail> {
    // One byte more tells whether the first line is whole.
    let end = log_file::end(path, limit.saturating_add(1))?;
    let (bytes, from) = (end.bytes, end.before);
    let newline = |bytes: &[u8]| bytes.iter().position(|byte| *byte == b'\n');
    let begin = if bytes.len() as u64 <= limit {
        0
    } else {
        newline(&bytes).map_or(bytes.len(), |at| at + 1)
    };
    let end = if growing {
        bytes
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |at| at + 1)
    } else {
        bytes.len()
    };
    let lines = bytes.get(begin..end).unwrap_or_default();
    Ok(Tail {
        text: String::from_utf8_lossy(lines).into_owned(),
        skipped: from + begin as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    #[test]
    fn whole_lines_from_the_end() {
        let path = std::env::temp_dir().join(format!("luz-tail-{}.log", std::process::id()));
        let tail = |text: &str, limit, growing| {
            std::fs::write(&path, text).unwrap();
            let tail = read(&path, limit, growing).unwrap();
            (tail.text, tail.skipped)
        };
        let whole = |text: &str| (text.to_string(), 0);
        assert_eq!(tail("one\ntwo\n", 100, false), whole("one\ntwo\n"));
        assert_eq!(tail("one\ntwo\n", 8, false), whole("one\ntwo\n"));
        assert_eq!(tail("one\ntwo\n", 7, false), ("two\n".into(), 4));
        assert_eq!(tail("one\ntwo\n", 4, false), ("two\n".into(), 4));
        assert_eq!(tail("one\ntwo\nthr", 100, true), whole("one\ntwo\n"));
        assert_eq!(tail("one\ntwo\nthr", 100, false), whole("one\ntwo\nthr"));
        assert_eq!(tail("a line without an end", 5, false).0, "");
        assert_eq!(tail("a line without an end", 5, true).0, "");
        assert_eq!(tail("", 5, true), whole(""));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_log_that_is_written_can_be_read() {
        use std::io::Write;
        let path = std::env::temp_dir().join(format!("luz-tail-open-{}.log", std::process::id()));
        let mut writer = File::create(&path).unwrap();
        writer.write_all(b"one\ntwo\nth").unwrap();
        assert_eq!(read(&path, 100, true).unwrap().text, "one\ntwo\n");
        writer.write_all(b"ree\n").unwrap();
        assert_eq!(read(&path, 100, true).unwrap().text, "one\ntwo\nthree\n");
        drop(writer);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn a_log_that_was_turned_is_read_with_its_previous_part() {
        let name = format!("luz-tail-parts-{}.log", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::write(log_file::previous(&path), "one\ntwo\n").unwrap();
        std::fs::write(&path, "three\n").unwrap();
        assert_eq!(read(&path, 100, false).unwrap().text, "one\ntwo\nthree\n");
        let end = read(&path, 11, false).unwrap();
        assert_eq!((end.text.as_str(), end.skipped), ("two\nthree\n", 4));
        std::fs::remove_file(log_file::previous(&path)).unwrap();
        std::fs::remove_file(&path).unwrap();
    }
}
