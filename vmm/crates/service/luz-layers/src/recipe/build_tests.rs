// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of the layer a recipe makes.

use std::fs;
use std::path::Path;

use super::tests::{Folder, facts};
use super::*;
use crate::{IMAGE, erofs};

fn good(folder: &Folder) -> Source {
    folder.apk(
        "a.apk",
        "org.example.a",
        26,
        &["lib/x86_64/liba.so", "lib/arm64-v8a/liba.so"],
        true,
    );
    folder.apk("p.apk", "org.example.p", 26, &[], true);
    folder.apk("u.apk", "org.example.u", 26, &[], true);
    folder.write("files/tool", "#!/system/bin/sh\n");
    folder.write("files/sounds/a.ogg", "a");
    folder.write("files/sounds/more/b.ogg", "bb");
    folder.write("first.sh", "echo one\r\necho two\r\n");
    folder.open(
        r#"{ "luz_recipe": "1.0", "name": "Mine", "apps": [
      { "file": "a.apk" }, { "file": "p.apk", "install": "privileged" }, { "file": "u.apk", "install": "user" } ],
    "files": [ { "from": "files/tool", "to": "/product/bin/tool", "mode": "0755", "owner": "root:shell" },
      { "from": "files/sounds", "to": "/system_ext/media/sounds" } ],
    "remove": [ "/product/app/Calendar" ],
    "properties": { "persist.sys.a": "1" },
    "scripts": [ { "file": "first.sh" }, { "file": "first.sh", "run": "every_start", "timeout_s": 5 } ] }"#,
    )
}

#[test]
fn a_recipe_becomes_a_layer() {
    let folder = Folder::new("build");
    let source = good(&folder);
    let dir = folder.0.join("layer");
    let mut stages = Vec::new();
    let plan = source.plan(&facts());
    let built = build(&source, &facts(), &plan, &dir, &mut |stage, percent| {
        stages.push((stage.to_string(), percent));
        false
    })
    .unwrap();
    assert_eq!(
        built.packages,
        ["org.example.a", "org.example.p", "org.example.u"]
    );
    assert_eq!(built.partitions, ["product", "system_ext"]);
    assert_eq!((built.api_level, built.added_permissions), (37, 1));
    let recipe = built.recipe.unwrap();
    assert_eq!(recipe.removed, ["product/app/Calendar"]);
    assert_eq!(recipe.setup, ["properties", "scripts", "apps"]);
    assert_eq!(stages.first().unwrap().0, "read");
    assert_eq!(*stages.last().unwrap(), ("build".to_string(), 100));
    assert!(!folder.0.join("layer.work").exists());

    // The reader of layers refuses a whiteout: the tree is looked at in a layer without one.
    assert!(erofs::extract(&dir.join(IMAGE), &folder.0.join("back")).is_err());
    let mut plain = good(&folder);
    plain.recipe.remove.clear();
    let plan = plain.plan(&facts());
    build(&plain, &facts(), &plan, &dir, &mut |_, _| false).unwrap();
    let back = folder.0.join("back");
    let _ = fs::remove_dir_all(&back);
    erofs::extract(&dir.join(IMAGE), &back).unwrap();
    for path in [
        "product/app/org.example.a/org.example.a.apk",
        "product/app/org.example.a/lib/x86_64/liba.so",
        "product/priv-app/org.example.p/org.example.p.apk",
        "product/etc/permissions/privapp-permissions-luzarix-layer.xml",
        "product/bin/tool",
        "system_ext/media/sounds/more/b.ogg",
        "setup/apps/0/base.apk",
        "setup/scripts/1.sh",
    ] {
        assert!(back.join(path).is_file(), "{path}");
    }
    assert!(!back.join("product/app/org.example.a/lib/arm64").exists());
    let script = fs::read_to_string(back.join("setup/scripts/0.sh")).unwrap();
    assert_eq!(script, "echo one\necho two\n");
    let setup = fs::read_to_string(back.join("setup/setup.json")).unwrap();
    let setup: serde_json::Value = serde_json::from_str(&setup).unwrap();
    assert_eq!(setup["luz_setup"], "1.0");
    assert_eq!(setup["build"].as_str().unwrap().len(), 32);
    assert_eq!(
        setup["apps"][0]["files"],
        serde_json::json!(["apps/0/base.apk"])
    );
    assert_eq!(setup["scripts"][1]["run"], "every_start");
    assert_eq!(setup["scripts"][0]["timeout_s"], 60);
}

#[test]
fn a_build_ends_when_asked_and_leaves_no_files() {
    let folder = Folder::new("cancel");
    let source = good(&folder);
    let dir: &Path = &folder.0.join("layer");
    let plan = source.plan(&facts());
    for stage in ["read", "build"] {
        let result = build(&source, &facts(), &plan, dir, &mut |now, _| now == stage);
        assert!(matches!(result, Err(Failure::Cancelled)), "{stage}");
        assert!(!dir.with_extension("work").exists(), "{stage}");
    }
}
