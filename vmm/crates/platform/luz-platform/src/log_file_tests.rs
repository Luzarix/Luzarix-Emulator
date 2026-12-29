// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A folder of one test, with a log of 16 bytes a part.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let folder = std::env::temp_dir().join(format!("luz-log-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        Place(folder)
    }

    fn path(&self) -> PathBuf {
        self.0.join("a.log")
    }

    fn log(&self) -> LogFile {
        LogFile::bounded(self.path(), 16)
    }

    /// The previous part and the current one.
    fn parts(&self) -> (String, String) {
        let read = |path: PathBuf| fs::read_to_string(path).unwrap_or_default();
        (read(previous(&self.path())), read(self.path()))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn both(older: &str, newer: &str) -> (String, String) {
    (older.into(), newer.into())
}

#[test]
fn names_the_previous_part() {
    let named = |name: &str| previous(Path::new(name)).display().to_string();
    assert_eq!(named("logcat.log"), "logcat.1.log");
    assert_eq!(named("runtime.jsonl"), "runtime.1.jsonl");
    assert_eq!(named("plain"), "plain.1");
}

#[test]
fn turns_at_the_bound_on_a_whole_line() {
    let place = Place::new("turn");
    let mut log = place.log();
    log.write(b"first\nsecond\nto");
    assert_eq!(place.parts(), both("", "first\nsecond\nto"));
    // The line that was begun ends in the part it is in, a byte over the bound.
    log.write(b"p\nfourth\n");
    assert_eq!(place.parts(), both("first\nsecond\ntop\n", "fourth\n"));
    log.write(b"fifth\nsixth\nseventh\n");
    assert_eq!(place.parts(), both("fourth\nfifth\n", "sixth\nseventh\n"));
}

#[test]
fn a_line_longer_than_the_bound_is_cut_a_sixteenth_over_it() {
    let place = Place::new("long");
    let mut log = place.log();
    log.write(b"ab\n");
    log.write(b"0123456789012345678901234\nz\n");
    assert_eq!(place.parts(), both("01234567890123456", "78901234\nz\n"));
}

#[test]
fn goes_on_after_the_last_run_and_turns_what_it_left() {
    let place = Place::new("again");
    fs::write(place.path(), "0123456789abcde\n").unwrap();
    place.log().write(b"next\n");
    assert_eq!(place.parts(), both("0123456789abcde\n", "next\n"));
}

#[test]
fn a_write_error_loses_lines_but_not_the_log() {
    let place = Place::new("error");
    let mut log = place.log();
    log.write(b"one\n");
    // A folder in the log's place: nothing can be written.
    log.open = None;
    fs::remove_file(place.path()).unwrap();
    fs::create_dir(place.path()).unwrap();
    log.write(b"two\nthr");
    log.write(b"more\n");
    fs::remove_dir(place.path()).unwrap();
    log.write(b"ee\nfour\n");
    assert_eq!(place.parts().1, "four\n");
}

#[test]
fn a_part_left_in_the_middle_of_a_line_is_ended_before_what_follows_a_loss() {
    let place = Place::new("torn");
    fs::write(place.path(), "half").unwrap();
    let mut log = place.log();
    log.lost = true;
    log.write(b"of this\nwhole\n");
    assert_eq!(place.parts().1, "half\nwhole\n");
}

#[test]
fn bounds_a_log_of_another_program_at_its_next_start() {
    let place = Place::new("start");
    fs::write(place.path(), "0123").unwrap();
    turn_if_over(&place.path(), 5);
    assert_eq!(place.parts(), both("", "0123"));
    turn_if_over(&place.path(), 4);
    assert_eq!(place.parts(), both("0123", ""));
}

#[test]
fn reads_the_end_over_both_parts() {
    let place = Place::new("end");
    let read = |limit| {
        let end = end(&place.path(), limit).map_err(|error| error.kind())?;
        Ok::<_, io::ErrorKind>((String::from_utf8(end.bytes).unwrap(), end.before))
    };
    assert_eq!(read(100), Err(io::ErrorKind::NotFound));
    fs::write(previous(&place.path()), "old\n").unwrap();
    assert_eq!(read(100), Ok(("old\n".into(), 0)));
    fs::write(place.path(), "new\n").unwrap();
    assert_eq!(read(100), Ok(("old\nnew\n".into(), 0)));
    assert_eq!(read(6), Ok(("d\nnew\n".into(), 2)));
    assert_eq!(read(3), Ok(("ew\n".into(), 5)));
}
