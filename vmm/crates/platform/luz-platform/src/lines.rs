// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! JSON lines from a byte stream with a size limit: an over-long line is skipped to its end and reported, never
//! buffered whole.

use std::io::{self, Read};

const CHUNK_BYTES: usize = 64 * 1024;

/// One line of the stream, without its `\n`.
#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Message(Vec<u8>),
    /// A line longer than the limit, with its length in bytes; its content is gone.
    TooLong(usize),
}

/// Splits a stream into lines of at most `limit` bytes.
pub struct LineReader<R> {
    inner: R,
    limit: usize,
    pending: Vec<u8>,
    /// Bytes of `pending` already searched for a line end.
    searched: usize,
    /// Bytes of an over-long line dropped so far; `None` while the current line fits.
    skipped: Option<usize>,
    chunk: Vec<u8>,
}

impl<R: Read> LineReader<R> {
    pub fn new(inner: R, limit: usize) -> LineReader<R> {
        LineReader {
            inner,
            limit,
            pending: Vec::new(),
            searched: 0,
            skipped: None,
            chunk: vec![0; CHUNK_BYTES],
        }
    }

    /// The next line; `None` at the end of the stream (a last line without `\n` is dropped).
    pub fn next_line(&mut self) -> io::Result<Option<Line>> {
        loop {
            if let Some(line) = self.take_line() {
                return Ok(Some(line));
            }
            if self.pending.len() > self.limit {
                let dropped = self.skipped.unwrap_or(0) + self.pending.len();
                self.skipped = Some(dropped);
                self.pending.clear();
                self.searched = 0;
            }
            let count = self.inner.read(&mut self.chunk)?;
            if count == 0 {
                return Ok(None);
            }
            self.pending.extend_from_slice(&self.chunk[..count]);
        }
    }

    fn take_line(&mut self) -> Option<Line> {
        let end = self.pending[self.searched..]
            .iter()
            .position(|&byte| byte == b'\n')
            .map(|offset| self.searched + offset);
        let Some(end) = end else {
            self.searched = self.pending.len();
            return None;
        };
        let mut line: Vec<u8> = self.pending.drain(..=end).collect();
        line.pop();
        self.searched = 0;
        if let Some(dropped) = self.skipped.take() {
            return Some(Line::TooLong(dropped + line.len()));
        }
        if line.len() > self.limit {
            return Some(Line::TooLong(line.len()));
        }
        Some(Line::Message(line))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reader that hands out at most `step` bytes per read.
    struct Trickle<'a> {
        data: &'a [u8],
        step: usize,
    }

    impl Read for Trickle<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let count = self.step.min(buf.len()).min(self.data.len());
            buf[..count].copy_from_slice(&self.data[..count]);
            self.data = &self.data[count..];
            Ok(count)
        }
    }

    fn lines(data: &[u8], step: usize, limit: usize) -> Vec<Line> {
        let mut reader = LineReader::new(Trickle { data, step }, limit);
        let mut out = Vec::new();
        while let Some(line) = reader.next_line().expect("read") {
            out.push(line);
        }
        out
    }

    #[test]
    fn splits_lines_across_reads() {
        let got = lines(b"ab\ncd\n\nef", 1, 16);
        let want = vec![
            Line::Message(b"ab".to_vec()),
            Line::Message(b"cd".to_vec()),
            Line::Message(Vec::new()),
        ];
        assert_eq!(got, want);
    }

    #[test]
    fn reports_an_over_long_line_and_goes_on() {
        let mut data = vec![b'x'; 100];
        data.extend_from_slice(b"\nok\n");
        assert_eq!(
            lines(&data, 7, 10),
            vec![Line::TooLong(100), Line::Message(b"ok".to_vec())]
        );
        assert_eq!(
            lines(&data, 4096, 10),
            vec![Line::TooLong(100), Line::Message(b"ok".to_vec())]
        );
    }

    #[test]
    fn a_line_at_the_limit_fits() {
        assert_eq!(
            lines(b"0123456789\n", 3, 10),
            vec![Line::Message(b"0123456789".to_vec())]
        );
    }
}
