#![cfg(target_os = "linux")]
//! ADR-008 owned-listener check against a spawned child we own. The only
//! executable is this test binary; no runtime or network peer is involved.
use autoference_core::supervision::owned_listener::{prove_owned_listener, OwnedListenerError};
use std::io::{self, BufRead, BufReader, Write};
use std::net::{Ipv4Addr, TcpListener};
use std::process::{self, Command, Stdio};
use std::thread;
use std::time::Duration;

#[path = "support/owned_child.rs"]
mod owned_child;
use owned_child::OwnedChild;

const ROLE: &str = "AUTOFERENCE_OWNED_LISTENER_ROLE";

fn child_role(role: &str) -> io::Result<()> {
    let mut held = Vec::new();
    if role == "listen" {
        held.push(TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?);
        held.push(TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))?);
    }
    // Stderr: libtest writes its own lines to stdout under --nocapture.
    let ports: Vec<String> = held.iter().map(|l| l.local_addr().map(|a| a.port().to_string()))
        .collect::<io::Result<_>>()?;
    writeln!(io::stderr(), "ports {}", ports.join(" "))?;
    // Finite fallback; the parent terminates its owned child on drop.
    thread::sleep(Duration::from_secs(30));
    Ok(())
}

#[test]
fn listener_process_entry() {
    if let Ok(role) = std::env::var(ROLE) {
        process::exit(if child_role(&role).is_ok() { 0 } else { 2 });
    }
}

fn spawn(role: &str) -> (OwnedChild, Vec<u16>) {
    let mut child = OwnedChild(
        Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "listener_process_entry", "--nocapture"])
            .env(ROLE, role)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap(),
    );
    let mut line = String::new();
    BufReader::new(child.0.stderr.take().unwrap()).read_line(&mut line).unwrap();
    let ports = line.strip_prefix("ports").expect("child report").split_whitespace()
        .map(|port| port.parse().unwrap()).collect();
    (child, ports)
}

#[test]
fn owned_child_loopback_listener_is_proven_and_wildcard_port_does_not_interfere() {
    let (mut child, ports) = spawn("listen");
    let [loopback, wildcard] = ports[..] else { panic!("ports {ports:?}") };
    let pid = child.0.id();
    assert_eq!(prove_owned_listener(pid, loopback).map(|proof| proof.port()), Ok(loopback));
    assert_eq!(prove_owned_listener(pid, wildcard), Err(OwnedListenerError::NotLoopback));
    assert!(child.0.try_wait().unwrap().is_none());
}

#[test]
fn listener_held_by_another_process_refuses() {
    let (mut child, ports) = spawn("idle");
    assert!(ports.is_empty());
    // Bound after the owned child exists, so the child cannot hold it.
    let foreign = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = foreign.local_addr().unwrap().port();
    assert_eq!(prove_owned_listener(child.0.id(), port), Err(OwnedListenerError::NotOwned));
    assert!(child.0.try_wait().unwrap().is_none());
}

#[test]
fn reaped_child_refuses() {
    let (mut child, ports) = spawn("listen");
    let pid = child.0.id();
    child.terminate().unwrap();
    // Deliberately violates the hold-the-unreaped-child contract to show the
    // distinct refusal. Immediate PID reuse would also refuse, differently.
    assert_eq!(prove_owned_listener(pid, ports[0]), Err(OwnedListenerError::ChildGone));
}

#[test]
fn exited_unreaped_child_refuses() {
    let (mut child, ports) = spawn("listen");
    let pid = child.0.id();
    child.0.kill().unwrap(); // no wait: the zombie keeps its PID
    let zombie = (0..400).any(|_| {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
        let exited = stat.rsplit_once(") ").is_some_and(|(_, rest)| rest.starts_with('Z'));
        if !exited { thread::sleep(Duration::from_millis(5)); }
        exited
    });
    assert!(zombie);
    // Observed: EACCES on a zombie's fd directory for a non-root reader; root
    // reads an empty table. Callers learn the exit itself from try_wait.
    assert!(matches!(
        prove_owned_listener(pid, ports[0]),
        Err(OwnedListenerError::DescriptorsUnavailable | OwnedListenerError::NoListener)
    ));
}
