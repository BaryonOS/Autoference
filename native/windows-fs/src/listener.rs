//! Which program listens on a port of this computer (ADR-008, decision 1).
use std::mem::{offset_of, size_of};
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_MODULE, MIB_TCPROW_OWNER_MODULE, MIB_TCPTABLE_OWNER_MODULE,
    TCP_TABLE_CLASS, TCP_TABLE_OWNER_MODULE_CONNECTIONS, TCP_TABLE_OWNER_MODULE_LISTENER,
};

const IPV4: u32 = 2;
const IPV6: u32 = 23;
/// A larger table refuses instead of being cut.
const MAX_TABLE_BYTES: u32 = 16 << 20;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ListenerError {
    Unavailable,
    NoListener,
    MultipleListeners,
    NotLoopback,
    NotOwned,
}

/// Proof that one program listened on the port. Two are equal only for the
/// same program, port and moment of opening, so a port that was closed and
/// opened again in between is noticed.
#[must_use]
#[derive(Debug, Eq, PartialEq)]
pub struct Listener { pid: u32, port: u16, opened: i64 }

impl Listener {
    pub fn port(&self) -> u16 { self.port }
    pub fn pid(&self) -> u32 { self.pid }
}

/// Which program holds the other end of a connection over 127.0.0.1 from
/// `client` to `server`. `None` while Windows does not list that end.
pub fn answering(client: u16, server: u16) -> Result<Option<u32>, ListenerError> {
    let is = |raw: u32, port: u16| u16::from_be((raw & 0xffff) as u16) == port;
    let local = |raw: u32| u32::from_be(raw) == 0x7f00_0001;
    let rows = table::<MIB_TCPROW_OWNER_MODULE>(IPV4, TCP_TABLE_OWNER_MODULE_CONNECTIONS)?;
    let mut ends = rows.iter().filter(|row| local(row.dwLocalAddr) && local(row.dwRemoteAddr)
        && is(row.dwLocalPort, server) && is(row.dwRemotePort, client));
    match (ends.next(), ends.next()) {
        (None, _) => Ok(None),
        (Some(end), None) => Ok(Some(end.dwOwningPid).filter(|pid| *pid != 0)),
        _ => Err(ListenerError::Unavailable),
    }
}

/// Accept `port` only if exactly one listener has it, on 127.0.0.1, and it
/// belongs to `pid`. Any listener on it over IPv6 refuses. Keep the `Child` of
/// `pid` open, so that the number cannot name another program, and check
/// before and after this call that it still runs.
///
/// This says who listens now, not who answers later: Windows lets a second
/// program join a port whose first program allowed sharing it. Check each
/// connection too before anything secret goes over it.
pub fn prove_listener(pid: u32, port: u16) -> Result<Listener, ListenerError> {
    let on_port = |raw: u32| u16::from_be((raw & 0xffff) as u16) == port;
    let other = table::<MIB_TCP6ROW_OWNER_MODULE>(IPV6, TCP_TABLE_OWNER_MODULE_LISTENER)?.iter().filter(|row| on_port(row.dwLocalPort)).count();
    let found: Vec<_> = table::<MIB_TCPROW_OWNER_MODULE>(IPV4, TCP_TABLE_OWNER_MODULE_LISTENER)?.into_iter().filter(|row| on_port(row.dwLocalPort)).collect();
    match (found.as_slice(), other) {
        ([], 0) => Err(ListenerError::NoListener),
        ([], 1) => Err(ListenerError::NotLoopback),
        ([one], 0) if u32::from_be(one.dwLocalAddr) != 0x7f00_0001 => Err(ListenerError::NotLoopback),
        ([one], 0) if pid == 0 || one.dwOwningPid != pid => Err(ListenerError::NotOwned),
        // Without the moment of opening a reopened port would look the same.
        ([one], 0) if one.liCreateTimestamp <= 0 => Err(ListenerError::Unavailable),
        ([one], 0) => Ok(Listener { pid, port, opened: one.liCreateTimestamp }),
        _ => Err(ListenerError::MultipleListeners),
    }
}

/// All listeners or connections of one address family. `Row` must be the row
/// type Windows gives for `family` in the tables with owner modules.
fn table<Row: Copy>(family: u32, class: TCP_TABLE_CLASS) -> Result<Vec<Row>, ListenerError> {
    // Both families put the rows at the same place: after the count, aligned to eight bytes.
    let start = offset_of!(MIB_TCPTABLE_OWNER_MODULE, table);
    let mut length = 1 << 14;
    // The table can grow between two calls.
    for _ in 0..8 {
        if length > MAX_TABLE_BYTES { return Err(ListenerError::Unavailable); }
        let mut buffer = vec![0u64; (length as usize).div_ceil(8)];
        // SAFETY: an aligned live buffer of at least `length` bytes and its length.
        let code = unsafe {
            GetExtendedTcpTable(buffer.as_mut_ptr().cast(), &mut length, 0, family, class, 0)
        };
        if code == ERROR_INSUFFICIENT_BUFFER { continue; }
        if code != NO_ERROR { return Err(ListenerError::Unavailable); }
        let bytes = buffer.as_ptr().cast::<u8>();
        // SAFETY: the buffer holds at least the count, which comes first.
        let count = unsafe { bytes.cast::<u32>().read() } as usize;
        if count.checked_mul(size_of::<Row>()).and_then(|size| size.checked_add(start)).is_none_or(|end| end > buffer.len() * 8) {
            return Err(ListenerError::Unavailable);
        }
        // SAFETY: every row lies inside the buffer, checked above; rows are plain numbers.
        return Ok((0..count).map(|i| unsafe { bytes.add(start + i * size_of::<Row>()).cast::<Row>().read_unaligned() }).collect());
    }
    Err(ListenerError::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
