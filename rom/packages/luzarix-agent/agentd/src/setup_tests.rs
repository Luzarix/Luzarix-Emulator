// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The order of a device's setup, what is done once per build and what at every start, with stand-ins for Android.

use std::cell::RefCell;
use std::sync::{Arc, Mutex};

use super::*;
use crate::pm::Sink;
use crate::setup_manifest::parse;

const LOWER: &str = "00000000000000000000000000000001";
const UPPER: &str = "00000000000000000000000000000002";

#[derive(Clone, Default)]
struct Packages(Arc<Mutex<Vec<String>>>, bool);

impl Sink for Packages {
    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.0.lock().unwrap().push(format!("{} bytes", data.len()));
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<(), String> {
        Ok(())
    }
}

impl Pm for Packages {
    fn create(&self, size: u64) -> Result<u32, String> {
        self.0.lock().unwrap().push(format!("create {size}"));
        Ok(1)
    }

    fn writer(&self, _: u32, file: &str, size: u64) -> Result<Box<dyn Sink>, String> {
        self.0.lock().unwrap().push(format!("write {file} {size}"));
        Ok(Box::new(self.clone()))
    }

    fn commit(&self, _: u32) -> Result<(), String> {
        self.0.lock().unwrap().push("commit".into());
        if self.1 { Err("INSTALL_FAILED_INSUFFICIENT_STORAGE".into()) } else { Ok(()) }
    }

    fn abandon(&self, _: u32) {
        self.0.lock().unwrap().push("abandon".into());
    }

    fn packages(&self) -> Result<String, String> {
        Ok(String::new())
    }

    fn dump(&self, _: &str) -> Result<String, String> {
        Ok(String::new())
    }
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let folder = std::env::temp_dir().join(format!("agent-setup-{name}-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        Folder(folder)
    }

    /// The layer `index` with `members` in its `setup.json` and the files of an app and a script.
    fn layer(&self, index: usize, build: &str, members: &str) -> PathBuf {
        let root = self.0.join("layers").join(index.to_string());
        let setup = root.join("setup");
        fs::create_dir_all(setup.join("apps/0")).unwrap();
        fs::create_dir_all(setup.join("scripts")).unwrap();
        fs::write(setup.join("apps/0/base.apk"), "base").unwrap();
        fs::write(setup.join("apps/0/split_1.apk"), "split").unwrap();
        let out = self.0.join("out");
        fs::write(setup.join("scripts/0.sh"), format!("echo {index} first >> {}", out.display())).unwrap();
        fs::write(setup.join("scripts/1.sh"), format!("echo {index} every >> {}", out.display())).unwrap();
        let text = format!("{{\"luz_setup\":\"1.0\",\"build\":\"{build}\",\"name\":\"L{index}\",{members}}}");
        fs::write(setup.join("setup.json"), text).unwrap();
        root
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What Android was asked to do by `step`, a line per command.
fn commands(folder: &Folder, pm: &dyn Pm, step: impl Fn(&Device)) -> Vec<String> {
    let asked = RefCell::new(Vec::new());
    let run = |_: &str, args: &[&str]| {
        asked.borrow_mut().push(args.join(" "));
        Ok(())
    };
    step(&Device { run: &run, pm, shell: "/bin/sh", done: &folder.0.join("done") });
    asked.into_inner()
}

#[test]
fn properties_are_set_by_the_top_layer_and_persistent_ones_once() {
    let folder = Folder::new("properties");
    let lower = folder.layer(0, LOWER, r#""properties":{"persist.a":"1","debug.a":"1","debug.b":"1"}"#);
    let upper = folder.layer(1, UPPER, r#""properties":{"persist.a":"2","debug.a":"2"}"#);
    let set = |roots: &[PathBuf]| commands(&folder, &Packages::default(), |device| set_properties(&read(roots), device));
    assert_eq!(set(std::slice::from_ref(&upper)), ["debug.a 2", "persist.a 2"]);
    assert_eq!(set(std::slice::from_ref(&upper)), ["debug.a 2"]);
    // A layer added below does not change what the device has had since the first start of the one above.
    assert_eq!(set(&[lower.clone(), upper]), ["debug.a 2", "debug.b 1"]);
    assert_eq!(set(&[lower]), ["debug.a 1", "debug.b 1"]);
}

#[test]
fn the_first_start_is_done_once_and_every_start_each_time() {
    let folder = Folder::new("start");
    let members = r#""settings":{"system":{"font_scale":"1.15"},"global":{"a":"b"}},
        "apps":[{"package":"org.example.notes","files":["apps/0/base.apk","apps/0/split_1.apk"]}],
        "scripts":[{"name":"every.sh","file":"scripts/1.sh","run":"every_start","timeout_s":5},
                   {"name":"first.sh","file":"scripts/0.sh","run":"first_start","timeout_s":5}]"#;
    let roots = [folder.layer(0, LOWER, members), folder.layer(1, UPPER, members)];
    let pm = Packages::default();
    let start = || commands(&folder, &pm, |device| after_boot(&read(&roots), device));
    let settings = ["settings put system font_scale 1.15", "settings put global a b"];
    assert_eq!(start(), [settings, settings].concat());
    let installed = ["create 9", "write base.apk 4", "4 bytes", "write split_1.apk 5", "5 bytes", "commit"];
    assert_eq!(*pm.0.lock().unwrap(), [installed, installed].concat());
    assert_eq!(start(), Vec::<String>::new());
    assert_eq!(pm.0.lock().unwrap().len(), 12);
    let out = fs::read_to_string(folder.0.join("out")).unwrap();
    assert_eq!(out.lines().collect::<Vec<_>>(), ["0 first", "1 first", "0 every", "1 every", "0 every", "1 every"]);
}

#[test]
fn a_refused_app_is_tried_again_at_the_next_start() {
    let folder = Folder::new("refused");
    let members = r#""apps":[{"package":"a.b","files":["apps/0/base.apk"]},{"package":"c.d","files":["apps/0/none.apk"]}]"#;
    let roots = [folder.layer(0, LOWER, members)];
    let full = Packages(Arc::default(), true);
    let start = |pm: &Packages| commands(&folder, pm, |device| after_boot(&read(&roots), device));
    start(&full);
    assert_eq!(*full.0.lock().unwrap(), ["create 4", "write base.apk 4", "4 bytes", "commit", "abandon"]);
    let pm = Packages::default();
    start(&pm);
    start(&pm);
    assert_eq!(pm.0.lock().unwrap().last().unwrap(), "commit");
    assert_eq!(pm.0.lock().unwrap().len(), 4, "installed once");
}

#[test]
fn a_manifest_reaches_nothing_outside_its_layer() {
    let of = |members: &str| {
        let text = format!("{{\"luz_setup\":\"1.0\",\"build\":\"{LOWER}\",\"name\":\"x\",{members}}}");
        parse(&text, Path::new("/layer/setup"))
    };
    let setup = of(r#""properties":{"ro.product.model":"x","ro.build.tags":"x","debug.a b":"x","debug.a":"x","debug.c":"x\ny"}"#);
    assert_eq!(setup.unwrap().properties, [("debug.a".to_string(), "x".to_string())]);
    for file in ["../../product/a.sh", "/data/a.sh", "scripts/../../a.sh", "./a.sh", ""] {
        let script = format!("\"scripts\":[{{\"file\":\"{file}\",\"run\":\"every_start\"}}]");
        assert!(of(&script).is_err(), "{file}");
        assert!(of(&format!("\"apps\":[{{\"package\":\"a.b\",\"files\":[\"{file}\"]}}]")).is_err(), "{file}");
    }
    let long = of(r#""scripts":[{"file":"scripts/0.sh","run":"every_start","timeout_s":99999}]"#);
    assert_eq!(long.unwrap().scripts[0].timeout.as_secs(), 600);
    for text in ["{}", r#"{"luz_setup":"2.0","build":"x"}"#, r#"{"luz_setup":"1.0","build":"../../../data/x"}"#] {
        assert!(parse(text, Path::new("/")).is_err(), "{text}");
    }
}
