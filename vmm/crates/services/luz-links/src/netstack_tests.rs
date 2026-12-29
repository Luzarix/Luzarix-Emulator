// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! The cases of `tests/runtime/test_netstack.py` for `luz-net` itself: run when it is built
//! (`host/netstack/luz-net.exe`, or the file `LUZ_NET_EXE` names).

use std::sync::{Arc, Mutex};

use super::*;

fn luz_net() -> Option<PathBuf> {
    let built = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../host/netstack")
        .join(EXE);
    std::env::var_os("LUZ_NET_EXE")
        .map(PathBuf::from)
        .into_iter()
        .chain([built])
        .find(|exe| exe.is_file())
}

fn scratch(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("luz-links-net-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_missing_stack_does_not_start() {
    let folder = scratch("missing");
    let stack = NetStack::new(
        folder.join(EXE),
        r"\\.\pipe\x".to_string(),
        String::new(),
        folder.join("luz-net.log"),
        Arc::new(|_| {}),
    );
    assert_eq!(
        stack.start(),
        Err(NetError::Start(
            "luz-net did not start (see luz-net.log)".to_string()
        ))
    );
    assert_eq!(stack.stats(), Err(NetError::NotRunning));
    assert_eq!(available(&folder.join("crosvm.exe")), None);
    std::fs::write(folder.join(EXE), b"").unwrap();
    assert_eq!(
        available(&folder.join("crosvm.exe")),
        Some(folder.join(EXE))
    );
}

#[test]
fn luz_net_answers_over_its_stdin() {
    let Some(exe) = luz_net() else {
        eprintln!("luz-net.exe is not built (host/netstack); skipped");
        return;
    };
    let folder = scratch("live");
    let logs = Arc::new(Mutex::new(Vec::<String>::new()));
    let lines = Arc::clone(&logs);
    let stack = NetStack::new(
        exe,
        format!(r"\\.\pipe\luzarix-net-test-{}", std::process::id()),
        "socks5://u:secret@127.0.0.1:9".to_string(),
        folder.join("luz-net.log"),
        Arc::new(move |line| lines.lock().unwrap().push(line.to_string())),
    );
    let command = format!("{:?}", stack.command(&stack.proxy()));
    assert!(command.contains("--proxy") && !command.contains("secret"));
    stack.start().unwrap();
    let stats = stack.stats().unwrap();
    assert_eq!(
        (
            stats["upstream"].as_str(),
            stats["tcp_connections"].as_i64()
        ),
        (Some("socks5://127.0.0.1:9"), Some(0))
    );
    assert_eq!(
        stack.set_proxy("http://127.0.0.1:3128").unwrap(),
        "http://127.0.0.1:3128"
    );
    assert_eq!(stack.set_proxy("").unwrap(), "direct");
    assert!(matches!(
        stack.set_proxy("ftp://h:1"),
        Err(NetError::Refused(_))
    ));
    stack.stop();
    assert_eq!(stack.stats(), Err(NetError::NotRunning));
    assert!(
        !logs
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains("secret"))
    );
    let log = std::fs::read(folder.join("luz-net.log")).unwrap();
    assert!(!String::from_utf8_lossy(&log).contains("secret"));
}
