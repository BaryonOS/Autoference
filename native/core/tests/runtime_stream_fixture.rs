//! R03.1 software-only fake runtime byte transport. No production HTTP client,
//! arbitrary endpoint, external host, model, prompt or empirical workload.
use autoference_core::runtime::stream::{
    ColdRequest, CompletionAccounting, CompletionStream, StreamError, StreamEvent,
};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

const CHUNK: &[u8] = b"data: {\"stop\":false,\"content\":\"fixture\",\"tokens\":[7]}\n\n";
const FINAL: &[u8] = b"data: {\"stop\":true,\"truncated\":false,\"timings\":{\"prompt_n\":3,\"predicted_n\":1,\"cache_n\":0,\"prompt_ms\":1.5,\"predicted_ms\":2.5}}\n\ndata: [DONE]\n\n";
const POLL: Duration = Duration::from_millis(25);

#[derive(Clone, Copy)]
enum FakeMode {
    Complete,
    Disconnect,
    Stall,
}

/// The listener remains bound from port selection through accept. The fake
/// server has a finite accept, write and idle deadline; no detached worker
/// should wait indefinitely if a test fails.
fn fake_runtime(mode: FakeMode) -> (TcpStream, thread::JoinHandle<io::Result<()>>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let endpoint = listener.local_addr().unwrap();
    listener.set_nonblocking(true).unwrap();
    let worker = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut socket = loop {
            match listener.accept() {
                Ok((socket, _)) => break socket,
                Err(error) if error.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                    thread::sleep(POLL);
                }
                Err(error) => return Err(error),
            }
        };
        socket.set_nonblocking(false)?;
        socket.set_write_timeout(Some(Duration::from_secs(2)))?;
        for bytes in CHUNK.chunks(4) {
            socket.write_all(bytes)?;
        }
        match mode {
            FakeMode::Complete => {
                for bytes in FINAL.chunks(7) {
                    socket.write_all(bytes)?;
                }
            }
            FakeMode::Disconnect => {}
            FakeMode::Stall => {
                // Wait only for this owned fixture client to close. No request
                // bytes or other user data are expected or retained.
                socket.set_read_timeout(Some(Duration::from_secs(3)))?;
                let mut byte = [0];
                match socket.read(&mut byte) {
                    Ok(0) => {}
                    Ok(_) => return Err(io::Error::new(io::ErrorKind::InvalidData, "unexpected fixture request")),
                    Err(error) if error.kind() == io::ErrorKind::ConnectionReset => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Ok(())
    });
    let socket = TcpStream::connect_timeout(&endpoint, Duration::from_secs(2)).unwrap();
    socket.set_read_timeout(Some(POLL)).unwrap();
    (socket, worker)
}

/// Test-only example of a bounded pull caller. Process every returned event
/// before consuming more of the read buffer or making another read. On a
/// failed/expired/cancelled codec, the owning test drops the socket; no remote
/// cancellation or production guard semantics are inferred.
fn consume_fixture(
    socket: &mut TcpStream,
    timeout: Duration,
    cancel_on_chunk: bool,
) -> Result<CompletionAccounting, StreamError> {
    let request = ColdRequest::new(&[1, 2, 3], 1)?;
    let mut stream = CompletionStream::new(&request, Instant::now() + timeout);
    let cancel = AtomicBool::new(false);
    let mut buffer = [0; 13];
    loop {
        stream.advance(&[], &cancel)?;
        match socket.read(&mut buffer) {
            Ok(0) => return stream.finish(&cancel),
            Ok(count) => {
                let mut consumed = 0;
                while consumed < count {
                    let step = stream.advance(&buffer[consumed..count], &cancel)?;
                    assert!(step.consumed > 0 && step.consumed <= count - consumed);
                    consumed += step.consumed;
                    if let Some(StreamEvent::Chunk { content, token_ids }) = step.event {
                        assert_eq!(content, "fixture");
                        assert_eq!(token_ids, vec![7]);
                        if cancel_on_chunk {
                            cancel.store(true, Ordering::Release);
                        }
                    }
                    stream.advance(&[], &cancel)?;
                }
            }
            Err(error) if matches!(error.kind(), io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => {}
            Err(_) => return Err(StreamError::Disconnected),
        }
    }
}

#[test]
fn owned_loopback_fragmented_body_and_early_disconnect() {
    for mode in [FakeMode::Complete, FakeMode::Disconnect] {
        let (mut socket, worker) = fake_runtime(mode);
        let result = consume_fixture(&mut socket, Duration::from_secs(2), false);
        drop(socket);
        worker.join().unwrap().unwrap();
        match mode {
            FakeMode::Complete => assert_eq!(result.unwrap().generated_tokens, 1),
            FakeMode::Disconnect => assert_eq!(result, Err(StreamError::Disconnected)),
            _ => unreachable!(),
        }
    }
}

#[test]
fn owned_loopback_stall_cancels_or_times_out_without_completion() {
    for cancel in [true, false] {
        let (mut socket, worker) = fake_runtime(FakeMode::Stall);
        let timeout = if cancel { Duration::from_secs(2) } else { Duration::from_millis(400) };
        let result = consume_fixture(&mut socket, timeout, cancel);
        drop(socket);
        worker.join().unwrap().unwrap();
        assert_eq!(result, Err(if cancel { StreamError::Cancelled } else { StreamError::Deadline }));
    }
}
