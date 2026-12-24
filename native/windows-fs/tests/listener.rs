//! The listener checks against real sockets of this program.
#![cfg(windows)]

use autoference_windows_fs::listener::{answering, prove_listener, ListenerError};
use std::net::TcpListener;

fn listen(address: &str) -> (TcpListener, u16) {
    let listener = TcpListener::bind(address).unwrap();
    let port = listener.local_addr().unwrap().port();
    (listener, port)
}

#[test]
fn only_the_owner_of_one_loopback_listener_is_accepted() {
    let own = std::process::id();
    let (listener, port) = listen("127.0.0.1:0");
    let proof = prove_listener(own, port).unwrap();
    assert_eq!(proof.port(), port);
    assert_eq!(prove_listener(own, port).unwrap(), proof);
    assert_eq!(prove_listener(own + 4, port), Err(ListenerError::NotOwned));
    assert_eq!(prove_listener(0, port), Err(ListenerError::NotOwned));
    drop(listener);
    assert_eq!(prove_listener(own, port), Err(ListenerError::NoListener));
    // Opened again: the same program and port, but not the same listener.
    // The clock behind the moment of opening moves in steps.
    std::thread::sleep(std::time::Duration::from_millis(50));
    // Another program may take the free port first; then there is nothing to compare.
    if let Ok(_again) = TcpListener::bind(("127.0.0.1", port)) {
        assert_ne!(prove_listener(own, port).unwrap(), proof);
    }
}

#[test]
fn the_program_that_answers_a_connection_is_named_before_it_accepts() {
    let (listener, port) = listen("127.0.0.1:0");
    let stream = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    let client = stream.local_addr().unwrap().port();
    assert_eq!(answering(client, port), Ok(Some(std::process::id())));
    let _accepted = listener.accept().unwrap();
    assert_eq!(answering(client, port), Ok(Some(std::process::id())));
    assert_eq!(answering(port, port), Ok(None));
}

#[test]
fn listeners_that_others_can_reach_or_share_are_refused() {
    let own = std::process::id();
    let (_all, port) = listen("0.0.0.0:0");
    assert_eq!(prove_listener(own, port), Err(ListenerError::NotLoopback));
    let (_other, port) = listen("127.0.0.2:0");
    assert_eq!(prove_listener(own, port), Err(ListenerError::NotLoopback));
    let (_v6, port) = listen("[::1]:0");
    assert_eq!(prove_listener(own, port), Err(ListenerError::NotLoopback));
    if let Ok(_both) = TcpListener::bind(("127.0.0.1", port)) {
        assert_eq!(prove_listener(own, port), Err(ListenerError::MultipleListeners));
    }
}
