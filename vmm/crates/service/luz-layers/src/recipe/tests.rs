// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of recipes: what is refused, with which line.

use std::fs;
use std::path::PathBuf;

use super::*;
use crate::apk::tests::{manifest_of, write_apk};

/// A folder of the test with a recipe in it.
pub(super) struct Folder(pub PathBuf);

impl Folder {
    pub fn new(tag: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("luz-recipe-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("recipe/files")).unwrap();
        Folder(dir)
    }

    pub fn root(&self) -> PathBuf {
        self.0.join("recipe")
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.root().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    pub fn apk(&self, name: &str, package: &str, min_sdk: u32, libraries: &[&str], signed: bool) {
        let manifest = manifest_of(package, min_sdk, &["android.permission.REBOOT"]);
        write_apk(&self.root().join(name), &manifest, libraries, signed);
    }

    pub fn open(&self, recipe: &str) -> Source {
        self.write(FILE, recipe);
        Source::open(&self.root()).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(super) fn facts() -> Facts {
    let folders = [
        "product/app/Calendar",
        "product/app/Music",
        "product/priv-app/Dialer",
    ];
    Facts {
        arch: "x86_64".into(),
        api_level: 37,
        image: Some("android-17-x86_64-luz".into()),
        missing: None,
        app_folders: Some(Ok(folders.map(String::from).to_vec())),
        mounts_layers: Some(true),
        applies_setup: Some(true),
    }
}

/// The line and member of every refusal.
fn refused(plan: &Plan) -> Vec<(usize, &str)> {
    let notes = plan.problems.iter();
    notes
        .map(|note| (note.line, note.member.as_str()))
        .collect()
}

#[test]
fn a_text_that_is_no_recipe_has_the_line() {
    let folder = Folder::new("text");
    for (text, line, word) in [
        (
            "{\n \"luz_recipe\": \"1.0\",\n \"name\": \"a\",\n \"ap\": []\n}",
            4,
            "ap",
        ),
        ("{\n \"luz_recipe\": \"1.0\",\n \"name\": 5\n}", 3, "string"),
        ("{\n \"luz_recipe\": \"1.0\",\n \"name\": \"a\"\n", 4, "EOF"),
        ("", 1, "EOF"),
    ] {
        folder.write(FILE, text);
        let note = Source::open(&folder.root()).err().unwrap();
        assert_eq!(note.line, line, "{text}");
        assert!(note.message.contains(word), "{}", note.message);
        assert!(!note.message.contains("at line"), "{}", note.message);
    }
    fs::remove_file(folder.root().join(FILE)).unwrap();
    assert!(Source::open(&folder.root()).is_err());
    folder.write(FILE, &" ".repeat((1 << 20) + 1));
    assert!(
        Source::open(&folder.root())
            .err()
            .unwrap()
            .message
            .contains("1 MiB")
    );
}

/// A mistake in most lines.
const REFUSED: &str = r#"{
  "luz_recipe": "1.0", "name": "x",
  "apps": [
    { "file": "arm.apk" },
    { "file": "unsigned.apk" },
    { "file": "later.apk" },
    { "file": "google.apk" },
    { "file": "files/a.txt" }
  ],
  "files": [
    { "from": "files/a.txt",
      "to": "/system/bin/a" },
    { "from": "../../a.txt", "to": "/product/media/a" },
    { "from": "files/a.txt", "to": "/product/media/b", "mode": "4755" },
    { "from": "files/a.txt", "to": "/product/media/c" },
    { "from": "files/a.txt", "to": "/product/media/C" },
    { "from": "files/a.txt", "to": "/product/media/c/d" }
  ],
  "remove": [
    "/product/app/Calendar",
    "/product/app/Clock",
    "/system/app/Traceur"
  ],
  "properties": {
    "ro.product.model": "Phone",
    "persist.sys.a": "1"
  },
  "settings": { "secure": {
    "android_id": "1" } },
  "scripts": [
    { "file": "files/a.txt",
      "timeout_s": 0 },
    { "file": "none.sh" }
  ]
}"#;

#[test]
fn every_refusal_comes_at_once_with_its_line() {
    let folder = Folder::new("refusals");
    folder.apk(
        "arm.apk",
        "org.example.arm",
        26,
        &["lib/arm64-v8a/a.so"],
        true,
    );
    folder.apk("unsigned.apk", "org.example.b", 26, &[], false);
    folder.apk("later.apk", "org.example.c", 99, &[], true);
    folder.apk("google.apk", "com.google.android.gms", 26, &[], true);
    folder.write("files/a.txt", "a");
    let source = folder.open(REFUSED);
    let plan = source.plan(&facts());
    let expected = [
        (4, "apps[0].file"),
        (5, "apps[1].file"),
        (6, "apps[2].file"),
        (7, "apps[3].file"),
        (8, "apps[4].file"),
        (12, "files[0].to"),
        (13, "files[1].from"),
        (14, "files[2].mode"),
        (16, "files[4].from"),
        (17, "files[5].from"),
        (21, "remove[1]"),
        (22, "remove[2]"),
        (25, "properties.ro.product.model"),
        (29, "settings.secure.android_id"),
        (32, "scripts[0].timeout_s"),
        (33, "scripts[1].file"),
    ];
    assert_eq!(refused(&plan), expected, "{:#?}", plan.problems);
    let text = |index: usize| plan.problems[index].message.as_str();
    assert!(text(0).contains("arm64-v8a") && text(1).contains("not signed"));
    assert!(text(2).contains("99") && text(3).contains("Google"));
    assert!(text(10).contains("Calendar, Music"), "{}", text(10));
    let built = build(
        &source,
        &facts(),
        &plan,
        &folder.0.join("layer"),
        &mut |_, _| false,
    );
    assert!(matches!(built, Err(Failure::Refused(notes)) if notes.len() == expected.len()));
    assert!(!folder.0.join("layer").exists() && !folder.0.join("layer.work").exists());
}

#[test]
fn an_image_is_needed_for_what_it_must_lack() {
    let folder = Folder::new("image");
    let source = folder.open(
        "{\n\"luz_recipe\": \"1.0\",\n\"name\": \"x\",\n\"image\": \"gone\",\n\"remove\": [\"/product/app/Music\"]\n}",
    );
    let missing = Facts {
        missing: Some("gone".into()),
        app_folders: None,
        ..facts()
    };
    assert_eq!(refused(&source.plan(&missing)), [(4, "image")]);
    let unnamed = Facts {
        app_folders: None,
        ..facts()
    };
    assert_eq!(refused(&source.plan(&unnamed)), [(5, "remove")]);
    let source = folder.open("{\n\"luz_recipe\": \"1.1\",\n\"name\": \"\"\n}");
    assert_eq!(
        refused(&source.plan(&facts())).len(),
        3,
        "version, name, empty"
    );
    let twice = "{\"luz_recipe\":\"1.0\",\"name\":\"x\",\"properties\":{\"debug.a\":\"1\",\n\"debug.a\":\"2\"}}";
    let older = Facts {
        applies_setup: Some(false),
        ..facts()
    };
    let plan = folder.open(twice).plan(&older);
    assert_eq!(refused(&plan), [(2, "properties.debug.a")]);
    assert_eq!(plan.warnings.len(), 1, "the image cannot apply it");
    let once = "{\"luz_recipe\":\"1.0\",\"name\":\"x\",\"properties\":{\"debug.a\":\"1\",\n\"ro.config.a\":\"2\"}}";
    let plan = folder.open(once).plan(&facts());
    assert_eq!((plan.problems.len(), plan.warnings.len()), (0, 1));
    assert_eq!(plan.warnings[0].line, 2);
}

#[test]
fn features_of_google_and_loose_apps_are_refused() {
    let folder = Folder::new("contents");
    folder.write(
        "files/perm/pixel.xml",
        "<permissions><feature name=\"com.google.android.feature.X\"/></permissions>",
    );
    folder.write(
        "files/perm/own.xml",
        "<permissions><feature name=\"org.example.x\"/></permissions>",
    );
    folder.apk("files/app.apk", "org.example.a", 26, &[], true);
    let source = folder.open(
        r#"{ "luz_recipe": "1.0", "name": "x", "files": [
    { "from": "files/perm", "to": "/product/etc/permissions" },
    { "from": "files/app.apk", "to": "/product/media/app.apk" },
    { "from": "files/app.apk", "to": "/product/overlay/Look.apk" },
    { "from": "files/perm/own.xml", "to": "/product/own.xml" } ] }"#,
    );
    let plan = source.plan(&facts());
    assert_eq!(
        refused(&plan),
        [
            (2, "files[0].from"),
            (3, "files[1].from"),
            (5, "files[3].from")
        ]
    );
    assert!(
        plan.problems[0]
            .message
            .starts_with("files/perm/pixel.xml: ")
    );
    assert_eq!(plan.file_count(), 2);
}
