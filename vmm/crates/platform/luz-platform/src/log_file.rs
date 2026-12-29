// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! A log with a bound (`docs/diagnostics.md`): at [`LOG_BOUND`] bytes `<name>.log` becomes `<name>.1.log`, of which one
//! is kept, and a new one begins at a whole line. Every writer of such a log is a [`LogFile`]; every reader takes both
//! parts through [`end`]. No other place knows the name of the previous part.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Of one part of a log.
pub const LOG_BOUND: u64 = 16 * 1024 * 1024;

/// The previous part of the log `path`: `logcat.log` has `logcat.1.log`.
pub fn previous(path: &Path) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_os_string();
    name.push(".1");
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    path.with_file_name(name)
}

/// Makes the log its previous part when it has `bound` bytes or more: for a log another program writes itself, so that
/// it can only be bounded before that program starts.
pub fn turn_if_over(path: &Path, bound: u64) {
    if fs::metadata(path).is_ok_and(|log| log.len() >= bound) {
        let _ = fs::rename(path, previous(path));
    }
}

struct Open {
    file: File,
    size: u64,
    /// The file is empty or ends with the end of a line.
    whole: bool,
}

impl Open {
    fn at(path: &Path) -> io::Result<Open> {
        let mut file = OpenOptions::new()
            .create(true)
            .read(true)
            .append(true)
            .open(path)?;
        let size = file.metadata()?.len();
        let mut last = *b"\n";
        if size > 0 {
            file.seek(SeekFrom::Start(size - 1))?;
            file.read_exact(&mut last)?;
        }
        Ok(Open {
            file,
            size,
            whole: last == *b"\n",
        })
    }

    fn put(&mut self, data: &[u8]) -> io::Result<()> {
        self.file.write_all(data)?;
        self.size += data.len() as u64;
        self.whole = data.last().map_or(self.whole, |byte| *byte == b'\n');
        Ok(())
    }
}

/// The writer of one bounded log. Writing never fails and never waits for a reader: what the disk does not take is
/// lost, and the log goes on with the next whole line.
pub struct LogFile {
    path: PathBuf,
    bound: u64,
    open: Option<Open>,
    /// Something was lost: what comes up to the next end of a line belongs to it.
    lost: bool,
}

impl LogFile {
    /// The log at `path` with the bound [`LOG_BOUND`]; the file is opened at the first write.
    pub fn new(path: PathBuf) -> LogFile {
        LogFile::bounded(path, LOG_BOUND)
    }

    pub fn bounded(path: PathBuf, bound: u64) -> LogFile {
        LogFile {
            path,
            bound,
            open: None,
            lost: false,
        }
    }

    /// Appends `data`, which may end in the middle of a line.
    pub fn write(&mut self, data: &[u8]) {
        if self.append(data).is_err() {
            self.open = None;
            self.lost = true;
        }
    }

    fn append(&mut self, mut data: &[u8]) -> io::Result<()> {
        if self.lost {
            let Some(end) = data.iter().position(|byte| *byte == b'\n') else {
                return Ok(());
            };
            data = &data[end + 1..];
            let open = self.opened()?;
            if !open.whole {
                open.put(b"\n")?;
            }
            self.lost = false;
        }
        while !data.is_empty() {
            let bound = self.bound;
            let open = self.opened()?;
            let take = fitting(data, open, bound);
            if take > 0 {
                open.put(&data[..take])?;
                data = &data[take..];
            } else if !self.turn() {
                // Somebody holds the file so that it cannot be renamed: it goes on, up to twice the bound.
                let open = self.opened()?;
                if open.size >= bound.saturating_mul(2) {
                    return Err(io::ErrorKind::FileTooLarge.into());
                }
                return open.put(data);
            }
        }
        Ok(())
    }

    fn opened(&mut self) -> io::Result<&mut Open> {
        let open = match self.open.take() {
            Some(open) => open,
            None => Open::at(&self.path)?,
        };
        Ok(self.open.insert(open))
    }

    /// Whether the log became its previous part.
    fn turn(&mut self) -> bool {
        self.open = None;
        match fs::rename(&self.path, previous(&self.path)) {
            Ok(()) => true,
            Err(error) => error.kind() == io::ErrorKind::NotFound,
        }
    }
}

/// How much of `data` goes into the part that is open; 0 when it has to be turned first. A part ends with a whole line;
/// a line that would not fit even alone goes a sixteenth over the bound and is cut there.
fn fitting(data: &[u8], open: &Open, bound: u64) -> usize {
    let room = usize::try_from(bound.saturating_sub(open.size)).unwrap_or(usize::MAX);
    if data.len() <= room {
        return data.len();
    }
    if let Some(end) = data[..room].iter().rposition(|byte| *byte == b'\n') {
        return end + 1;
    }
    if open.whole && open.size > 0 {
        return 0;
    }
    let ceiling = bound.saturating_add(bound / 16);
    let left = usize::try_from(ceiling.saturating_sub(open.size)).unwrap_or(usize::MAX);
    let line = data.iter().position(|byte| *byte == b'\n');
    line.map_or(data.len(), |end| end + 1).min(left)
}

/// The end of a log over both its parts.
pub struct End {
    pub bytes: Vec<u8>,
    /// Bytes of the two parts before `bytes`.
    pub before: u64,
}

/// The last `limit` bytes of the log `path`, its previous part first; `NotFound` when it has neither part. What is
/// written after the call began is not read.
pub fn end(path: &Path, limit: u64) -> io::Result<End> {
    let (older, newer) = parts(path)?;
    let older_size = older.as_ref().map_or(0, |part| part.1);
    let newer_size = newer.as_ref().map_or(0, |part| part.1);
    let before = (older_size + newer_size).saturating_sub(limit);
    let mut bytes = Vec::new();
    let mut skip = before;
    for (mut file, size) in [older, newer].into_iter().flatten() {
        let from = skip.min(size);
        skip -= from;
        file.seek(SeekFrom::Start(from))?;
        file.take(size - from).read_to_end(&mut bytes)?;
    }
    Ok(End { bytes, before })
}

type Part = Option<(File, u64)>;

fn part(path: &Path) -> io::Result<Part> {
    match File::open(path) {
        Ok(file) => {
            let size = file.metadata()?.len();
            Ok(Some((file, size)))
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// The previous part and the current one, of one moment: taken again when the log was turned in between.
fn parts(path: &Path) -> io::Result<(Part, Part)> {
    let mut attempts = 3;
    loop {
        let newer = part(path)?;
        let older = part(&previous(path))?;
        let size = newer.as_ref().map_or(0, |part| part.1);
        let turned = fs::metadata(path).map_or(0, |log| log.len()) < size;
        attempts -= 1;
        if !turned || attempts == 0 {
            return match (older, newer) {
                (None, None) => Err(io::ErrorKind::NotFound.into()),
                both => Ok(both),
            };
        }
    }
}

#[cfg(test)]
#[path = "log_file_tests.rs"]
mod tests;
