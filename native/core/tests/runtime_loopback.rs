//! ADR-008 loopback transport and readiness sequence against scripted
//! in-test servers on 127.0.0.1. No real runtime, model or external network.

use autoference_core::runtime::loopback::{
    await_ready, ApiKey, HttpError, LoopbackClient, ReadyError, Request, MAX_HEADER_BYTES,
};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

type Seen = Arc<Mutex<Vec<String>>>;

const KEY_BYTES: [u8; 32] = [0xab; 32];

fn key() -> ApiKey {
    ApiKey::from_bytes(KEY_BYTES).unwrap()
}

fn bearer() -> String {
    format!("Authorization: Bearer {}", "ab".repeat(32))
}

fn reply(status: &str, body: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

fn read_request(peer: &mut TcpStream) -> String {
    peer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut raw = Vec::new();
    let mut byte = [0; 1];
    while !raw.ends_with(b"\r\n\r\n") && peer.read(&mut byte).unwrap_or(0) == 1 {
        raw.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&raw).into_owned();
    let length = head
        .lines()
        .find_map(|l| l.strip_prefix("Content-Length: "))
        .map_or(0, |v| v.trim().parse().unwrap());
    let mut body = vec![0; length];
    peer.read_exact(&mut body).unwrap();
    head + &String::from_utf8_lossy(&body)
}

/// Accept at most `limit` connections; record each raw request, then write
/// the scripted response and close. The thread is never joined, so a failing
/// test cannot hang on it.
fn server(
    limit: usize,
    respond: impl Fn(usize, &str) -> Vec<u8> + Send + 'static,
) -> (LoopbackClient, Seen) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Seen::default();
    let record = Arc::clone(&seen);
    thread::spawn(move || {
        for index in 0..limit {
            let Ok((mut peer, _)) = listener.accept() else { return };
            let request = read_request(&mut peer);
            record.lock().unwrap().push(request.clone());
            let _ = peer.write_all(&respond(index, &request));
        }
    });
    let endpoint = SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    (client(endpoint), seen)
}

/// The scripted server runs in this very program.
fn client(endpoint: SocketAddrV4) -> LoopbackClient {
    let client = LoopbackClient::new(endpoint, Duration::from_millis(100)).unwrap();
    #[cfg(windows)]
    let client = client.answered_by(std::process::id());
    client
}

/// A conforming runtime: `/health` 503 `loading` times, then 200; `/props`
/// 401 without the exact key and 200 with it.
fn runtime(loading: usize) -> impl Fn(usize, &str) -> Vec<u8> {
    move |index, request| {
        if request.starts_with("GET /health ") {
            return if index < loading { reply("503 Service Unavailable", "{}") } else { reply("200 OK", "{}") };
        }
        if request.contains(&bearer()) {
            reply("200 OK", "{}")
        } else {
            reply("401 Unauthorized", "{}")
        }
    }
}

fn soon(ms: u64) -> Instant {
    Instant::now() + Duration::from_millis(ms)
}

fn paths(seen: &Seen) -> Vec<String> {
    seen.lock().unwrap().iter().map(|r| r.lines().next().unwrap().to_owned()).collect()
}

fn any_key_sent(seen: &Seen) -> bool {
    seen.lock().unwrap().iter().any(|r| r.to_ascii_lowercase().contains("authorization"))
}

#[test]
fn happy_path_sends_key_once_after_owned_check() {
    let (client, seen) = server(3, runtime(0));
    // Requests the server had recorded at each ownership check.
    let mut checks = Vec::new();
    let owned = || -> Result<(), ()> {
        checks.push(seen.lock().unwrap().len());
        Ok(())
    };
    await_ready(&client, &key(), soon(3000), &AtomicBool::new(false), owned).unwrap();
    // /health is 200 at once: before any request, before the key, after it.
    assert_eq!(checks, [0, 2, 3]);
    assert_eq!(paths(&seen), ["GET /health HTTP/1.1", "GET /props HTTP/1.1", "GET /props HTTP/1.1"]);
    let seen = seen.lock().unwrap();
    assert!(seen.iter().all(|r| r.contains("Connection: close\r\n")));
    assert!(!seen[0].contains("Authorization") && !seen[1].contains("Authorization"));
    assert!(seen[2].contains(&bearer()));
}

#[test]
fn health_503_is_polled_until_200() {
    let (client, seen) = server(5, runtime(2));
    let mut checks = Vec::new();
    let owned = || {
        checks.push(seen.lock().unwrap().len());
        Ok::<(), ()>(())
    };
    await_ready(&client, &key(), soon(3000), &AtomicBool::new(false), owned).unwrap();
    assert_eq!(paths(&seen)[..3], ["GET /health HTTP/1.1"; 3]);
    assert_eq!(paths(&seen).len(), 5);
    // Ownership is proven again after each loading reply (the caller's heartbeat).
    assert_eq!(checks, [0, 1, 2, 4, 5]);
}

#[test]
fn props_without_key_accepted_is_refused() {
    // The runtime does not enforce the key: every /props is 200.
    let (client, seen) = server(3, |_, _| reply("200 OK", "{}"));
    let result = await_ready(&client, &key(), soon(3000), &AtomicBool::new(false), || Ok::<(), ()>(()));
    assert_eq!(result, Err(ReadyError::KeyNotEnforced(200)));
    assert!(!any_key_sent(&seen));
}

#[test]
fn other_health_or_props_statuses_refuse() {
    let (client, _) = server(1, |_, _| reply("500 Internal Server Error", ""));
    let result = await_ready(&client, &key(), soon(3000), &AtomicBool::new(false), || Ok::<(), ()>(()));
    assert_eq!(result, Err(ReadyError::Health(500)));
    let (client, seen) = server(3, |i, r| if i == 2 { reply("403 Forbidden", "") } else { runtime(0)(i, r) });
    let result = await_ready(&client, &key(), soon(3000), &AtomicBool::new(false), || Ok::<(), ()>(()));
    assert_eq!(result, Err(ReadyError::Props(403)));
    assert_eq!(paths(&seen).len(), 3);
}

#[test]
fn redirects_are_refused() {
    let redirect = |_: usize, _: &str| b"HTTP/1.1 302 Found\r\nLocation: http://example.com/\r\nContent-Length: 0\r\n\r\n".to_vec();
    let (client, _) = server(1, redirect);
    let error = client.send(Request::Props, None, soon(2000), &AtomicBool::new(false)).unwrap_err();
    assert_eq!(error, HttpError::Redirect(302));
    let (client, seen) = server(2, redirect);
    let result = await_ready(&client, &key(), soon(2000), &AtomicBool::new(false), || Ok::<(), ()>(()));
    assert_eq!(result, Err(ReadyError::Http(HttpError::Redirect(302))));
    assert_eq!(paths(&seen).len(), 1);
    assert!(!any_key_sent(&seen));
}

#[test]
fn oversized_and_malformed_heads_are_refused() {
    let big = format!("HTTP/1.1 200 OK\r\nX-Fill: {}\r\nContent-Length: 0\r\n\r\n", "a".repeat(MAX_HEADER_BYTES));
    let cases: Vec<(Vec<u8>, HttpError)> = vec![
        (big.into_bytes(), HttpError::TooLarge),
        (b"HTTP/1.0 200 OK\r\nContent-Length: 0\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 O\nK\r\nContent-Length: 0\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 20 OK\r\nContent-Length: 0\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200OK\r\nContent-Length: 0\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 100 Continue\r\nContent-Length: 0\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 OK\r\nX-A: 1\r\n folded\r\nContent-Length: 0\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nContent-Length: 0\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 OK\r\nContent-Length: -1\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 99999999999\r\n\r\n".to_vec(), HttpError::TooLarge),
        (b"HTTP/1.1 200 OK\r\nX-A: a\nb\r\nContent-Length: 0\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 OK\r\nBad Name: 1\r\nContent-Length: 0\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 OK\r\n\r\n".to_vec(), HttpError::Malformed),
        (b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n".to_vec(), HttpError::Closed),
    ];
    for (response, expected) in cases {
        let (client, _) = server(1, move |_, _| response.clone());
        let error = client.send(Request::Health, None, soon(2000), &AtomicBool::new(false)).unwrap_err();
        assert_eq!(error, expected);
    }
}

/// Read to the end as `run_guarded_stream` does, retrying timed-out reads.
fn drain(body: &mut impl Read) -> io::Result<Vec<u8>> {
    drain_counting(body).map(|(out, _)| out)
}

fn drain_counting(body: &mut impl Read) -> io::Result<(Vec<u8>, usize)> {
    let mut out = Vec::new();
    let mut timeouts = 0;
    let mut buffer = [0; 3];
    let bound = Instant::now() + Duration::from_secs(10);
    loop {
        assert!(Instant::now() < bound, "drain did not finish");
        match body.read(&mut buffer) {
            Ok(0) => return Ok((out, timeouts)),
            Ok(count) => out.extend_from_slice(&buffer[..count]),
            Err(error) if error.kind() == io::ErrorKind::TimedOut || error.kind() == io::ErrorKind::WouldBlock => timeouts += 1,
            Err(error) => return Err(error),
        }
    }
}

#[test]
fn chunked_completion_body_survives_timeouts_mid_frame() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut peer, _) = listener.accept().unwrap();
        let request = read_request(&mut peer);
        // Each pause exceeds the client's 100 ms I/O slice.
        for part in [
            &b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhel"[..],
            b"lo\r\n1",
            b"0\r",
            b"\nworld, chunked!!\r",
            b"\n0\r\n",
            b"\r\n",
        ] {
            peer.write_all(part).unwrap();
            thread::sleep(Duration::from_millis(250));
        }
        request
    });
    let client = client(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port));
    let body = br#"{"prompt":[1,2,3]}"#;
    let mut response = client.send(Request::Completion(body), Some(&key()), soon(5000), &AtomicBool::new(false)).unwrap();
    assert_eq!(response.status, 200);
    let (decoded, timeouts) = drain_counting(&mut response.body).unwrap();
    assert_eq!(decoded, b"helloworld, chunked!!");
    assert!(timeouts >= 4, "{timeouts}");
    let request = server.join().unwrap();
    assert!(request.starts_with("POST /completion HTTP/1.1\r\n"));
    assert!(request.contains("Content-Length: 18\r\n") && request.ends_with(r#"{"prompt":[1,2,3]}"#));
}

#[test]
fn bad_chunk_framing_and_truncation_are_errors() {
    let cases: [(&str, io::ErrorKind); 8] = [
        ("zz\r\nab\r\n0\r\n\r\n", io::ErrorKind::InvalidData),
        ("123456789\r\n", io::ErrorKind::InvalidData),
        ("1000001\r\n", io::ErrorKind::InvalidData),
        ("2;ext=1\r\nab\r\n0\r\n\r\n", io::ErrorKind::InvalidData),
        ("\r\n", io::ErrorKind::InvalidData),
        ("2\r\nabX\r\n0\r\n\r\n", io::ErrorKind::InvalidData),
        ("2\r\nab\r\n0\r\nX-Trailer: 1\r\n\r\n", io::ErrorKind::InvalidData),
        ("4\r\nab", io::ErrorKind::UnexpectedEof),
    ];
    for (chunks, expected) in cases {
        let (client, _) = server(1, move |_, _| format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{chunks}").into_bytes());
        let mut response = client.send(Request::Health, None, soon(2000), &AtomicBool::new(false)).unwrap();
        assert_eq!(drain(&mut response.body).unwrap_err().kind(), expected, "{chunks:?}");
    }
    let (client, _) = server(1, |_, _| b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nshort".to_vec());
    let mut response = client.send(Request::Health, None, soon(2000), &AtomicBool::new(false)).unwrap();
    assert_eq!(drain(&mut response.body).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    let (client, _) = server(1, |_, _| b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nexactEXTRA".to_vec());
    let mut response = client.send(Request::Health, None, soon(2000), &AtomicBool::new(false)).unwrap();
    assert_eq!(drain(&mut response.body).unwrap(), b"exact");
}

#[test]
fn deadline_expires_while_health_stays_loading() {
    let (client, seen) = server(1000, |_, _| reply("503 Service Unavailable", "{}"));
    let started = Instant::now();
    let result = await_ready(&client, &key(), soon(400), &AtomicBool::new(false), || Ok::<(), ()>(()));
    assert_eq!(result, Err(ReadyError::Deadline));
    assert!(started.elapsed() < Duration::from_millis(1500));
    assert!(paths(&seen).iter().all(|p| p == "GET /health HTTP/1.1"));
    assert!(!any_key_sent(&seen));
}

#[test]
fn cancel_stops_polling() {
    let (client, seen) = server(1000, |_, _| reply("503 Service Unavailable", "{}"));
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&cancel);
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        flag.store(true, Ordering::Release);
    });
    let started = Instant::now();
    let result = await_ready(&client, &key(), soon(10_000), &cancel, || Ok::<(), ()>(()));
    assert_eq!(result, Err(ReadyError::Cancelled));
    assert!(started.elapsed() < Duration::from_secs(2));
    assert!(!any_key_sent(&seen));
    let error = client.send(Request::Health, None, soon(1000), &cancel).unwrap_err();
    assert_eq!(error, HttpError::Cancelled);
}

#[test]
fn cancel_during_a_long_backoff_returns_promptly() {
    // The server cancels while answering the fifth 503, when the backoff is
    // at its 200 ms maximum.
    let cancel = Arc::new(AtomicBool::new(false));
    let cancelled_at = Arc::new(Mutex::new(None));
    let (flag, at) = (Arc::clone(&cancel), Arc::clone(&cancelled_at));
    let (client, _) = server(10, move |index, _| {
        if index == 4 {
            *at.lock().unwrap() = Some(Instant::now());
            flag.store(true, Ordering::Release);
        }
        reply("503 Service Unavailable", "{}")
    });
    let result = await_ready(&client, &key(), soon(5000), &cancel, || Ok::<(), ()>(()));
    let returned = Instant::now();
    assert_eq!(result, Err(ReadyError::Cancelled));
    let cancelled_at = cancelled_at.lock().unwrap().unwrap();
    assert!(returned - cancelled_at < Duration::from_millis(100), "{:?}", returned - cancelled_at);
}

#[test]
fn owned_failure_first_means_server_sees_nothing() {
    let (client, seen) = server(3, runtime(0));
    let result = await_ready(&client, &key(), soon(2000), &AtomicBool::new(false), || Err("foreign listener"));
    assert_eq!(result, Err(ReadyError::Owned("foreign listener")));
    thread::sleep(Duration::from_millis(100));
    assert!(seen.lock().unwrap().is_empty());

    // A failure at the final re-check also refuses, after the key was proven.
    let (client, _) = server(3, runtime(0));
    let mut calls = 0;
    let owned = || {
        calls += 1;
        if calls == 1 { Ok(()) } else { Err("child exited") }
    };
    let result = await_ready(&client, &key(), soon(2000), &AtomicBool::new(false), owned);
    assert_eq!(result, Err(ReadyError::Owned("child exited")));
}

#[test]
fn ownership_lost_while_loading_never_sends_the_key() {
    let (client, seen) = server(3, runtime(0));
    let mut calls = 0;
    let owned = || {
        calls += 1;
        if calls == 1 { Ok(()) } else { Err("runtime exited") }
    };
    let result = await_ready(&client, &key(), soon(2000), &AtomicBool::new(false), owned);
    assert_eq!(result, Err(ReadyError::Owned("runtime exited")));
    thread::sleep(Duration::from_millis(100));
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2, "only /health and the unauthenticated /props");
    assert!(!seen.iter().any(|request| request.contains("Authorization")));
}

#[test]
fn only_127_0_0_1_with_a_port_is_accepted() {
    let timeout = Duration::from_millis(100);
    for ip in [Ipv4Addr::new(10, 0, 0, 1), Ipv4Addr::new(127, 0, 0, 2), Ipv4Addr::UNSPECIFIED, Ipv4Addr::BROADCAST] {
        assert_eq!(LoopbackClient::new(SocketAddrV4::new(ip, 8080), timeout).unwrap_err(), HttpError::NotLoopback);
    }
    let localhost = |port| SocketAddrV4::new(Ipv4Addr::LOCALHOST, port);
    assert_eq!(LoopbackClient::new(localhost(0), timeout).unwrap_err(), HttpError::NotLoopback);
    assert_eq!(LoopbackClient::new(localhost(8080), Duration::ZERO).unwrap_err(), HttpError::InvalidTimeout);
    assert_eq!(LoopbackClient::new(localhost(8080), timeout).unwrap().endpoint(), localhost(8080));
}

#[test]
fn key_never_appears_in_debug_output() {
    let key = key();
    let hex = "ab".repeat(32);
    assert_eq!(key.expose_hex(), hex);
    assert_eq!(format!("{key:?}"), "ApiKey(<redacted>)");
    assert_eq!(format!("{:?}", Request::Completion(b"secret prompt")), "Completion");
    assert!(ApiKey::from_bytes([0; 32]).is_err());
    let (client, _) = server(1, |_, request| {
        // A hostile server echoes the request, key included.
        format!("HTTP/1.1 200 OK\r\nX-Echo: {}\r\n\r\n", request.replace("\r\n", " ")).into_bytes()
    });
    let error = client.send(Request::Props, Some(&key), soon(2000), &AtomicBool::new(false)).unwrap_err();
    assert!(!format!("{error:?}").contains(&hex));
    let ready: ReadyError<()> = ReadyError::Http(error);
    assert!(!format!("{ready:?}").contains(&hex) && !format!("{client:?}").contains(&hex));
}
