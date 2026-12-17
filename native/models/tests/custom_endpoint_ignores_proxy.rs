//! Proxy environment variables are process-global, so this file holds one test
//! in its own process. An approved loopback inspection must connect directly
//! and never route through a configured (possibly remote) HTTP proxy.
#![cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]

use autoference_models::custom_discovery::AuthorizedLoopbackInspection;
use autoference_models::Provider;
use std::io::{ErrorKind, Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

#[test]
fn approved_loopback_inspection_ignores_proxy_environment() {
    // The "proxy" would answer with a valid model list if it were ever used.
    let proxy = TcpListener::bind("127.0.0.1:0").unwrap();
    proxy.set_nonblocking(true).unwrap();
    let proxy_url = format!("http://{}", proxy.local_addr().unwrap());
    for key in ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
        std::env::set_var(key, &proxy_url);
    }
    for key in ["NO_PROXY", "no_proxy"] {
        std::env::remove_var(key);
    }

    let target = TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = target.local_addr().unwrap();
    let body = r#"{"object":"list","data":[{"object":"model","id":"fixture"}]}"#;
    target.set_nonblocking(true).unwrap();
    // Bounded accept so a proxied request fails the test instead of hanging it.
    let worker = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut socket = loop {
            match target.accept() {
                Ok((socket, _)) => break socket,
                Err(error) if error.kind() == ErrorKind::WouldBlock && Instant::now() < deadline =>
                    thread::sleep(Duration::from_millis(5)),
                Err(_) => return false,
            }
        };
        socket.set_nonblocking(false).unwrap();
        socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut request = [0; 2048];
        let count = socket.read(&mut request).unwrap();
        assert!(request[..count].starts_with(b"GET /v1/models "));
        write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
        true
    });

    let observation = AuthorizedLoopbackInspection::from_selection(true, Provider::OpenAiCompatible, endpoint)
        .unwrap().inspect();
    assert!(worker.join().unwrap(), "the approved endpoint must be contacted directly");
    assert_eq!(observation.current().unwrap().state, "metadata_responded");
    assert!(matches!(proxy.accept(), Err(error) if error.kind() == ErrorKind::WouldBlock),
        "the configured proxy must not receive a connection");
}
