// Copyright 2026 The Luzarix Authors
// SPDX-License-Identifier: Apache-2.0
//! Opening a link that does something by being opened (the rotation link of a proxy, ADR 0049). Its address holds a key,
//! so no message of this module has it.

use std::time::Duration;

use ureq::Agent;

use crate::http::tls;

/// Opens `url` with `GET`, straight from this computer; any 2xx answer is a success. `Err`: why not, for people.
pub fn visit(url: &str, timeout: Duration) -> Result<(), String> {
    let config = Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .max_redirects(5)
        .proxy(None)
        .tls_config(tls())
        .build();
    let answered = Agent::new_with_config(config).get(url).call();
    let status = answered.map_err(|error| reason(&error, timeout))?.status();
    if status.is_success() {
        return Ok(());
    }
    Err(format!("the link answered {}", status.as_u16()))
}

fn reason(error: &ureq::Error, timeout: Duration) -> String {
    match error {
        ureq::Error::Timeout(_) => {
            format!("the link did not answer in {} s", timeout.as_secs())
        }
        ureq::Error::HostNotFound => "the host of the link is not known".into(),
        ureq::Error::Io(error) => format!("the link cannot be reached: {error}"),
        ureq::Error::NativeTls(_) | ureq::Error::Tls(_) => {
            "the link has no valid certificate".into()
        }
        ureq::Error::TooManyRedirects => "the link leads from one place to the next".into(),
        _ => "the link cannot be opened".into(),
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    use super::*;

    /// A link on loopback that gives `answer` once; `None`: it takes the connection and says nothing.
    fn link(answer: Option<&'static str>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/rotate?key=k3y", listener.local_addr().unwrap());
        thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0; 1024];
            let read = socket.read(&mut request).unwrap();
            assert!(request[..read].starts_with(b"GET /rotate?key=k3y "));
            match answer {
                Some(answer) => socket.write_all(answer.as_bytes()).unwrap(),
                None => thread::sleep(Duration::from_secs(3)),
            }
        });
        url
    }

    #[test]
    fn any_2xx_is_done_and_the_rest_says_why_without_the_link() {
        let visited = |answer| visit(&link(answer), Duration::from_secs(2));
        let ok = "HTTP/1.1 202 Accepted\r\ncontent-length: 0\r\n\r\n";
        assert_eq!(visited(Some(ok)), Ok(()));
        let refused = "HTTP/1.1 429 Too Many\r\ncontent-length: 0\r\n\r\n";
        assert_eq!(visited(Some(refused)), Err("the link answered 429".into()));
        assert_eq!(visited(None), Err("the link did not answer in 2 s".into()));
        for url in ["http://127.0.0.1:1/?key=k3y", "http://k3y", "https://"] {
            let why = visit(url, Duration::from_secs(2)).unwrap_err();
            assert!(!why.contains("k3y"), "{why}");
        }
    }
}
