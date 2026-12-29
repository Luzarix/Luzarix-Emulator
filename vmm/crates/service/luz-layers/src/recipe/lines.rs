// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Where each member of a recipe stands: its name, as `files[2].to`, and its line. Only for a text that `serde_json`
//! has accepted; what does not look like JSON ends the search.

use std::collections::HashMap;

/// The lines of a recipe's members.
#[derive(Debug, Default)]
pub struct Lines {
    known: HashMap<String, usize>,
    /// Members of one object with the same name: the later one wins without a word.
    pub repeated: Vec<(String, usize)>,
}

impl Lines {
    pub fn of(text: &str) -> Lines {
        let mut lines = Lines::default();
        let mut scan = Scan {
            text,
            at: 0,
            line: 1,
        };
        let _ = scan.value(String::new(), &mut lines, 0);
        lines
    }

    /// The line of `member`, or of the nearest member around it that the text has.
    pub fn line(&self, member: &str) -> usize {
        let mut name = member;
        loop {
            if let Some(line) = self.known.get(name) {
                return *line;
            }
            match name.rfind(['.', '[']) {
                Some(end) => name = &name[..end],
                None => return 1,
            }
        }
    }

    fn add(&mut self, name: String, line: usize) {
        if self.known.insert(name.clone(), line).is_some() {
            self.repeated.push((name, line));
        }
    }
}

struct Scan<'a> {
    text: &'a str,
    at: usize,
    line: usize,
}

const DEPTH: usize = 128;

impl Scan<'_> {
    fn peek(&mut self) -> Option<u8> {
        loop {
            let byte = *self.text.as_bytes().get(self.at)?;
            match byte {
                b'\n' => self.line += 1,
                b' ' | b'\t' | b'\r' => {}
                _ => return Some(byte),
            }
            self.at += 1;
        }
    }

    fn string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        let start = self.at;
        self.at += 1;
        loop {
            match *self.text.as_bytes().get(self.at)? {
                b'\\' => self.at += 2,
                b'"' => break,
                _ => self.at += 1,
            }
        }
        self.at += 1;
        serde_json::from_str(self.text.get(start..self.at)?).ok()
    }

    /// One value named `name`; the members in it go into `lines`.
    fn value(&mut self, name: String, lines: &mut Lines, depth: usize) -> Option<()> {
        if depth > DEPTH {
            return None;
        }
        match self.peek()? {
            b'{' => self.members(&name, lines, depth, b'}'),
            b'[' => self.members(&name, lines, depth, b']'),
            b'"' => self.string().map(|_| ()),
            _ => {
                let rest = &self.text.as_bytes()[self.at..];
                let end = rest.iter().position(|b| b" \t\r\n,]}".contains(b));
                self.at += end.unwrap_or(rest.len());
                Some(())
            }
        }
    }

    fn members(&mut self, name: &str, lines: &mut Lines, depth: usize, end: u8) -> Option<()> {
        self.at += 1;
        let mut index = 0;
        while self.peek()? != end {
            let (member, line) = if end == b'}' {
                let key = self.string()?;
                let line = self.line;
                (self.peek()? == b':').then(|| self.at += 1)?;
                let dot = if name.is_empty() { "" } else { "." };
                (format!("{name}{dot}{key}"), line)
            } else {
                (format!("{name}[{index}]"), self.line)
            };
            lines.add(member.clone(), line);
            self.value(member, lines, depth + 1)?;
            if self.peek()? == b',' {
                self.at += 1;
            }
            index += 1;
        }
        self.at += 1;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = r#"{
  "name": "a \" b",
  "files": [
    { "from": "x",
      "to": "/product/x" },
    { "from": "y", "to": "/product/y" }
  ],
  "properties": {
    "persist.a.b": "1",
    "persist.a.b": "2"
  }
}"#;

    #[test]
    fn members_have_their_lines() {
        let lines = Lines::of(TEXT);
        for (member, line) in [
            ("name", 2),
            ("files", 3),
            ("files[0].to", 5),
            ("files[1]", 6),
            ("files[1].to", 6),
            ("files[1].mode", 6),
            ("properties.persist.a.b", 10),
            ("remove[3]", 1),
        ] {
            assert_eq!(lines.line(member), line, "{member}");
        }
        assert_eq!(lines.repeated, [("properties.persist.a.b".to_string(), 10)]);
    }

    #[test]
    fn a_text_that_is_not_json_ends_the_search() {
        for text in [
            "",
            "{",
            "{\"a\"",
            "{\"a\":[1,",
            "\"\\",
            "{\"é\\",
            &"[".repeat(4000),
        ] {
            assert_eq!(Lines::of(text).line("a.b"), Lines::of(text).line("a"));
        }
    }
}
