// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! One test per kind of secret, on lines as the programs write them.

use std::path::Path;

use serde_json::json;

use super::*;

fn plain() -> Mask {
    Mask::new(Some(Path::new(r"C:\Users\Maria Lopez"))) // public-tree: allow
}

fn masked(mask: &Mask, line: &str) -> String {
    mask.text(line.to_string())
}

#[test]
fn proxies_with_a_password() {
    let mask = plain();
    let line = r#"{"level":"info","msg":"network: own stack on \\\\.\\pipe\\luzarix-net-5ab8, upstream socks5://customer-71@198.51.100.23:1080","target":"luzvm"}"#;
    assert_eq!(
        masked(&mask, line),
        r#"{"level":"info","msg":"network: own stack on \\\\.\\pipe\\luzarix-net-5ab8, upstream socks5://***","target":"luzvm"}"#
    );
    let line = "22:49:22.591902 upstream: http://bob:p%40ss@gate.example.net:8080";
    assert_eq!(masked(&mask, line), "22:49:22.591902 upstream: http://***");
    let line = "curl -x https://bob:hunter2@[2001:db8::7]:3128 failed";
    assert_eq!(masked(&mask, line), "curl -x https://*** failed");
}

#[test]
fn a_password_with_the_signs_of_an_address() {
    let line = "proxy socks5://jo:p@ss/w0rd@192.0.2.1:1080 refused";
    assert_eq!(masked(&plain(), line), "proxy socks5://*** refused");
    for url in [
        "socks5://jo:p@ss/w0rd@192.0.2.1:1080",
        "socks5://192.0.2.1:1080:jo:p@ss/w0rd",
        "http://192.0.2.1:1080:jo:p@ss/w0rd",
    ] {
        let mut mask = plain();
        mask.learn(&json!({ "proxy": url }));
        let shown = masked(&mask, "192.0.2.1:1080 took p@ss/w0rd");
        assert_eq!(shown, "***:1080 took ***", "{url}");
        let shown = masked(&mask, &format!("cannot use {url}"));
        assert!(
            !shown.contains("192.0") && !shown.contains("w0rd"),
            "{shown}"
        );
    }
}

#[test]
fn proxies_without_one() {
    let mask = plain();
    for (line, shown) in [
        (
            "network: upstream socks5://198.51.100.23:1080",
            "network: upstream socks5://***",
        ),
        (
            "network: upstream http://gate.example.net:8080",
            "network: upstream http://***",
        ),
        (
            r#""proxy": "http://gate.example.net:8080","#,
            r#""proxy": "http://***","#,
        ),
        ("network: upstream direct", "network: upstream direct"),
        (
            "GET https://example.org/upstream 200",
            "GET https://example.org/upstream 200",
        ),
    ] {
        assert_eq!(masked(&mask, line), shown);
    }
}

#[test]
fn a_known_proxy_without_its_url() {
    let mut mask = plain();
    let config = json!({ "network": { "mode": "wifi",
        "proxy": "socks5://customer-71:s3cr%40tpass@gate.example.net:1080" } });
    mask.learn(&config);
    for (line, shown) in [
        (
            "tcp 93.184.216.34:443: socks connect tcp gate.example.net:1080: i/o timeout",
            "tcp 93.184.216.34:443: socks connect tcp ***:1080: i/o timeout",
        ),
        (
            "dial tcp 198.51.100.23:1080: connect: refused",
            "dial tcp ***: connect: refused",
        ),
        (
            "auth failed for customer-71 (s3cr@tpass)",
            "auth failed for *** (***)",
        ),
        ("adb 127.0.0.1:1080", "adb 127.0.0.1:1080"),
        ("gate.example.network", "gate.example.network"),
    ] {
        assert_eq!(masked(&mask, line), shown);
    }
}

#[test]
fn a_proxy_set_while_the_device_ran() {
    let mut mask = plain();
    let log = concat!(
        "{\"msg\":\"network: upstream direct\"}\n",
        "{\"msg\":\"network: upstream http://203.0.113.9:3128\",\"target\":\"luzvm\"}\n"
    );
    mask.learn_log(log);
    assert_eq!(
        masked(&mask, "tcp: 203.0.113.9 is gone"),
        "tcp: *** is gone"
    );
    let mut mask = plain();
    mask.learn(
        &json!({ "upstream": { "kind": "socks5", "host": "203.0.113.9", "port": 9050,
        "username": "bob", "password": "abc" } }),
    );
    let line = "203.0.113.9:9050 bob abc";
    assert_eq!(
        masked(&mask, line),
        "***:9050 bob abc",
        "what is as short as a word is not hidden everywhere"
    );
}

#[test]
fn the_proxies_of_the_list() {
    let mut mask = plain();
    // The device's own document names only the word.
    mask.learn(&json!({ "network": { "proxy": "listed" } }));
    mask.proxy("socks5://customer-71:w0rd%2F1@gate.example.net:1080");
    mask.proxy("http://192.0.2.44:3128");
    let line = "gate.example.net (203.0.113.7:1080) as customer-71 w0rd/1, then 192.0.2.44:3128";
    assert_eq!(masked(&mask, line), "*** (***) as *** ***, then ***:3128");
    let line = "a proxy is listed; 203.0.113.7:443 and 127.0.0.1:1080 are none";
    assert_eq!(masked(&mask, line), line);
}

#[test]
fn a_proxy_on_this_computer_does_not_hide_its_address() {
    let mut mask = plain();
    mask.learn(&json!({ "proxy": "socks5://127.0.0.1:1080" }));
    let line = "crosvm pid 28792, adb 127.0.0.1:6660";
    assert_eq!(masked(&mask, line), line);
}

#[test]
fn tokens() {
    let mask = plain();
    let own = format!("luz_{}", "0a1b2c3d".repeat(8));
    for (line, shown) in [
        (
            "Authorization: Bearer abcDEF123.x_y-z",
            "Authorization: ***",
        ),
        (
            r#"D OkHttp  : authorization: Basic Ym9iOmh1bnRlcjI="#,
            "D OkHttp  : authorization: ***",
        ),
        (
            r#"headers {"Authorization":"Bearer 9f8e7d6c5b4a", "Accept":"*/*"}"#,
            r#"headers {"Authorization":"***", "Accept":"*/*"}"#,
        ),
        (
            "sent bearer 9f8e7d6c5b4a3210 to it",
            "sent bearer *** to it",
        ),
        (
            "the bearer capability of the call",
            "the bearer capability of the call",
        ),
        (
            "jwt eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.dozjgNryP4J3jVmN x",
            "jwt *** x",
        ),
        (
            "access_token=1a2b3c4d5e6f7a8b9c&expires=3600",
            "access_token=***&expires=3600",
        ),
        (
            "ActivityRecord token=Token{9b2c1d ActivityRecord{77 u0}}",
            "ActivityRecord token=Token{9b2c1d ActivityRecord{77 u0}}",
        ),
        ("Set-Cookie: sid=31d4d96e407a; Path=/", "Set-Cookie: ***"),
        (own.as_str(), "***"),
    ] {
        assert_eq!(masked(&mask, line), shown);
    }
}

#[test]
fn passwords_with_their_name() {
    let mask = plain();
    for (line, shown) in [
        ("login password=hunter2, ok", "login password=***, ok"),
        (
            r#"{"user":"bob","password":"correct horse"}"#,
            r#"{"user":"bob","password":"***"}"#,
        ),
        (
            r#"{"msg":"body {\"password\":\"hunter 2\"}"}"#,
            r#"{"msg":"body {\"password\":\"***\"}"}"#,
        ),
        ("client_secret: 'x y'", "client_secret: '***'"),
        ("wrong password entered", "wrong password entered"),
        (
            "DeviceUnlocked { password: None }",
            "DeviceUnlocked { password: None }",
        ),
        (
            "kmr_ta::secret: Setting HMAC key",
            "kmr_ta::secret: Setting HMAC key",
        ),
    ] {
        assert_eq!(masked(&mask, line), shown);
    }
}

#[test]
fn the_folder_of_the_user() {
    let mask = plain();
    for (line, shown) in [
        (
            r"open C:\Users\Maria Lopez\AppData\Local\x.log", // public-tree: allow
            r"open %USERPROFILE%\AppData\Local\x.log",
        ),
        (
            r#"spawning process: "c:\\users\\maria lopez\\crosvm.exe" "run-main""#, // public-tree: allow
            r#"spawning process: "%USERPROFILE%\\crosvm.exe" "run-main""#,
        ),
        ("in C:/Users/Maria Lopez", "in %USERPROFILE%"), // public-tree: allow
        (r"C:\Users\MARIAL~1\Temp", r"%USERPROFILE%\Temp"), // public-tree: allow
        (r"D:\Users\Other One\a b", r"%USERPROFILE%\a b"), // public-tree: allow
        (
            "ran /mnt/c/Users/maria/luz now", // public-tree: allow
            "ran %USERPROFILE%/luz now",
        ),
        ("/Users/maria/Library/x", "%USERPROFILE%/Library/x"),
        ("/data/user/0/com.example", "/data/user/0/com.example"),
        ("https://a.example/users/77", "https://a.example/users/77"),
    ] {
        assert_eq!(masked(&mask, line), shown);
    }
    let elsewhere = Mask::new(Some(Path::new(r"E:\Profiles\maria"))); // public-tree: allow
    assert_eq!(
        masked(&elsewhere, r"E:\Profiles\maria\x E:\Profiles\mariana"), // public-tree: allow
        r"%USERPROFILE%\x E:\Profiles\mariana"                          // public-tree: allow
    );
}

#[test]
fn lines_stay_lines() {
    let mask = plain();
    let text =
        "password:\nnext line\nupstream:\nhttp://example.org/\ntoken=\n0a1b2c3d4e5f6a7b8c9d\n";
    assert_eq!(masked(&mask, text), text);
}

#[test]
fn documents() {
    let mut document = json!({
        "name": "Phone 1",
        "network": { "mode": "wifi", "proxy": "http://gate.example.net:8080" },
        "state": { "upstream": { "kind": "socks5", "host": "gate.example.net", "port": 1080,
            "username": "bob", "password": "hunter2" }, "proxy": null },
        "log": ["open C:\\Users\\Maria Lopez\\a", 7], // public-tree: allow
        "token": "abc",
        "mobile": { "number": "+4915112345678", "country": "DE" },
        "stack": { "upstream": "direct" },
    });
    let mut mask = plain();
    mask.learn(&document);
    mask.document(&mut document);
    assert_eq!(
        document,
        json!({
            "name": "Phone 1",
            "network": { "mode": "wifi", "proxy": "http://***" },
            "state": { "upstream": { "kind": "socks5", "host": "***", "port": "***",
                "username": "***", "password": "***" }, "proxy": null },
            "log": ["open %USERPROFILE%\\a", 7],
            "token": "***",
            "mobile": { "number": "***", "country": "DE" },
            "stack": { "upstream": "direct" },
        })
    );
}
