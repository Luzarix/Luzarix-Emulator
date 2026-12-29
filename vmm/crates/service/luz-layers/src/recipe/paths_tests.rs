// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Tests of a recipe's paths.

use super::*;

#[test]
fn a_recipe_reads_only_its_folder() {
    let dir = std::env::temp_dir().join(format!("luz-recipe-paths-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let root = dir.join("recipe");
    fs::create_dir_all(root.join("файлы")).unwrap();
    fs::write(dir.join("secret.txt"), "x").unwrap();
    fs::write(root.join("файлы/a b.txt"), "x").unwrap();
    assert!(source(&root, "файлы/a b.txt").is_ok());
    for path in [
        "../secret.txt",
        "файлы/../../secret.txt",
        "/etc/passwd",
        "C:/Windows/win.ini",
        "C:win.ini",
        "файлы\\a b.txt",
        "файлы/a b.txt:stream",
        "файлы//a b.txt",
        "./файлы/a b.txt",
        "NUL",
        "файлы/com1.txt",
        "файлы/a b.txt.",
        "missing.txt",
        "",
    ] {
        assert!(source(&root, path).is_err(), "{path}");
    }
    let _ = fs::remove_dir_all(&dir);
}

/// A junction needs no rights on Windows, so an archive tool may make one.
#[cfg(windows)]
#[test]
fn links_are_not_followed() {
    let dir = std::env::temp_dir().join(format!("luz-recipe-links-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (root, outside) = (dir.join("recipe"), dir.join("outside"));
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.txt"), "x").unwrap();
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .args([root.join("inner"), outside.clone()])
        .output()
        .unwrap();
    assert!(made.status.success(), "{made:?}");
    assert!(
        source(&root, "inner/secret.txt")
            .unwrap_err()
            .contains("link")
    );
    assert!(source(&root, "inner").unwrap_err().contains("link"));
    assert!(inside(&root, &root.join("inner/secret.txt")).is_err());
    fs::remove_dir(root.join("inner")).unwrap();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_recipe_writes_only_where_it_may() {
    assert_eq!(
        target("/product/media/bootanimation.zip").as_deref(),
        Ok("product/media/bootanimation.zip")
    );
    assert!(target("/system_ext/bin/tool").is_ok());
    assert!(target("/product/etc/permissions/a.xml").is_ok());
    for path in [
        "/system/bin/sh",
        "/vendor/lib64/x.so",
        "/data/x",
        "product/x",
        "/product",
        "/product/",
        "/product/../system/x",
        "/product/etc/../../vendor/x",
        "/product/etc/build.prop",
        "/product/ETC/Build.prop",
        "/product/build.prop",
        "/system_ext/etc/selinux/x",
        "/product/etc/init/x.rc",
        "/product/apex/x.apex",
        "/product/app/A/A.apk",
        "/product/etc/luzarix",
        "/product/bin/luzarix-agentd",
        "/product/overlay/LuzarixBoard.apk",
        "/product/etc/a:b",
        "/product/etc/aux",
        "/product/etc/имя",
    ] {
        assert!(target(path).is_err(), "{path}");
    }
}

#[test]
fn only_folders_of_apps_can_be_left_out() {
    assert_eq!(
        app_folder("/product/app/Calendar").as_deref(),
        Ok("product/app/Calendar")
    );
    for path in [
        "/product/app",
        "/product/app/Calendar/Calendar.apk",
        "/product/etc/x",
        "/system/app/Traceur",
        "Calendar",
        "/product/app/..",
    ] {
        assert!(app_folder(path).is_err(), "{path}");
    }
}
