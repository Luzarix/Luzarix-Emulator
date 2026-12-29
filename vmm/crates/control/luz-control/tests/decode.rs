// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Server-side decoding: typed calls for good requests, the right JSON-RPC error for bad ones.

use luz_control::protocol::{Call, ErrorKind, Id, Outcome, Response, decode_request};

fn rejected(message: &str) -> Response {
    *decode_request(message.as_bytes()).expect_err("request must be rejected")
}

fn error_kind(response: &Response) -> ErrorKind {
    match &response.outcome {
        Outcome::Error(error) => error.data.kind,
        Outcome::Result(_) => panic!("expected an error response"),
    }
}

#[test]
fn request_without_params_decodes() {
    let request =
        decode_request(br#"{"jsonrpc":"2.0","id":1,"request_id":"r-1","method":"vm.pause"}"#)
            .expect("valid request");
    assert_eq!(request.call, Call::VmPause);
    assert_eq!(request.id, Id::Number(1));
}

#[test]
fn null_params_count_as_absent() {
    let message =
        br#"{"jsonrpc":"2.0","id":"a","request_id":"r","method":"vm.status","params":null}"#;
    assert_eq!(decode_request(message).expect("valid").call, Call::VmStatus);
}

#[test]
fn request_with_params_decodes() {
    let message = br#"{"jsonrpc":"2.0","id":2,"request_id":"r-2","method":"snapshot.save","params":{"name":"clean"}}"#;
    let request = decode_request(message).expect("valid request");
    assert_eq!(request.call.name(), "snapshot.save");
}

#[test]
fn broken_json_is_a_parse_error_without_id() {
    let response = rejected(r#"{"jsonrpc":"2.0","id":3"#);
    assert_eq!(error_kind(&response), ErrorKind::ParseError);
    assert_eq!(response.id, None);
}

#[test]
fn unknown_method_keeps_the_ids() {
    let response =
        rejected(r#"{"jsonrpc":"2.0","id":4,"request_id":"r-4","method":"vm.teleport"}"#);
    assert_eq!(error_kind(&response), ErrorKind::MethodNotFound);
    assert_eq!(response.id, Some(Id::Number(4)));
    assert_eq!(response.request_id.map(|r| r.0), Some("r-4".to_string()));
}

#[test]
fn wrong_params_are_invalid_params() {
    let response = rejected(
        r#"{"jsonrpc":"2.0","id":5,"request_id":"r-5","method":"snapshot.save","params":{"title":"x"}}"#,
    );
    assert_eq!(error_kind(&response), ErrorKind::InvalidParams);
}

#[test]
fn params_on_a_method_without_params_are_rejected() {
    let response = rejected(
        r#"{"jsonrpc":"2.0","id":6,"request_id":"r-6","method":"vm.kill","params":{"now":true}}"#,
    );
    assert_eq!(error_kind(&response), ErrorKind::InvalidParams);
}

#[test]
fn empty_params_count_as_absent() {
    let message = br#"{"jsonrpc":"2.0","id":6,"request_id":"r-6","method":"vm.kill","params":{}}"#;
    let request = decode_request(message).expect("clients send {} for no params");
    assert_eq!(request.call, Call::VmKill);
}

#[test]
fn envelope_errors_are_invalid_request() {
    let cases = [
        r#"{"jsonrpc":"1.0","id":7,"request_id":"r","method":"vm.kill"}"#,
        r#"{"jsonrpc":"2.0","request_id":"r","method":"vm.kill"}"#,
        r#"{"jsonrpc":"2.0","id":7,"method":"vm.kill"}"#,
        r#"{"jsonrpc":"2.0","id":7,"request_id":"","method":"vm.kill"}"#,
        r#"{"jsonrpc":"2.0","id":7,"request_id":"r"}"#,
        r#"[1, 2, 3]"#,
    ];
    for case in cases {
        assert_eq!(
            error_kind(&rejected(case)),
            ErrorKind::InvalidRequest,
            "{case}"
        );
    }
}

#[test]
fn error_codes_follow_json_rpc() {
    assert_eq!(ErrorKind::ParseError.code(), -32700);
    assert_eq!(ErrorKind::MethodNotFound.code(), -32601);
    assert_eq!(ErrorKind::VmState.code(), -32001);
    assert!(ErrorKind::Busy.retryable() && !ErrorKind::InvalidParams.retryable());
}
