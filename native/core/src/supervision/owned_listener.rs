//! ADR-008 decision 1: Linux owned-listener observation (read-only).
//! Port P is accepted only if, across `/proc/net/tcp` and `/proc/net/tcp6`,
//! exactly one socket listens on P, it is bound to 127.0.0.1, and its inode
//! appears as `socket:[inode]` among `/proc/<pid>/fd` links. Everything else
//! refuses. The caller must hold the unreaped `Child` for `pid`, so the PID
//! cannot name a reused process, and must check that the child has not
//! exited before and after this call (ADR-008 decision 4, steps a and f).
//! `ChildGone` means the PID is absent; an exited but unreaped child refuses
//! as `DescriptorsUnavailable` (EACCES for a non-root reader) or
//! `NoListener`, so only `try_wait` names the exit.
//! Limits: the inode-to-descriptor mapping as an ownership proof is not
//! confirmed in a primary source (ADR-008, unverified facts). The kernel does
//! not snapshot the socket tables atomically, so the readiness sequence
//! repeats this check; two witnesses are equal only for the same socket inode.
//! The listening row must also belong to this process's effective uid, which
//! the child inherits. No signal, write or network I/O is performed.
use rustix::fs::{fstatfs, readlinkat, Dir, PROC_SUPER_MAGIC};
use rustix::io::Errno;
use rustix::process::geteuid;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{ErrorKind, Read};

/// Hard caps; exceeding any of them refuses instead of truncating.
// shortcut: whole-table caps let enough local sockets force a refusal (availability
// only, fails closed); stream rows and cap only rows on P if that is hit in practice.
const MAX_TABLE_BYTES: usize = 16 << 20;
const MAX_TABLE_ROWS: usize = 131_072;
const MAX_DESCRIPTORS: usize = 4096;
const TCP_LISTEN: &str = "0A";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Table {
    Tcp,
    Tcp6,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OwnedListenerError {
    InvalidRequest,
    PidNamespace,
    NotProcfs,
    ChildGone,
    DescriptorsUnavailable,
    TooManyDescriptors,
    TableUnavailable(Table),
    TableOversized(Table),
    TableMalformed(Table),
    NoListener,
    MultipleListeners,
    NotLoopback,
    NotOwned,
}
use OwnedListenerError as E;

/// Observation witness; only this module constructs it.
#[must_use]
#[derive(Debug, Eq, PartialEq)]
pub struct OwnedLoopbackListener {
    port: u16,
    inode: u64,
}

impl OwnedLoopbackListener {
    pub fn port(&self) -> u16 {
        self.port
    }
}

pub fn prove_owned_listener(pid: u32, port: u16) -> Result<OwnedLoopbackListener, OwnedListenerError> {
    if pid == 0 || pid > i32::MAX as u32 || port == 0 {
        return Err(E::InvalidRequest);
    }
    same_pid_namespace()?;
    let owned = socket_inodes(pid)?;
    let tcp = read_table("/proc/net/tcp", Table::Tcp)?.ok_or(E::TableUnavailable(Table::Tcp))?;
    // With IPv6 disabled the table is absent, and no IPv6 listener can exist.
    let tcp6 = read_table("/proc/net/tcp6", Table::Tcp6)?;
    let inode = decide(&tcp, tcp6.as_deref(), port, geteuid().as_raw().into(), &owned)?;
    Ok(OwnedLoopbackListener { port, inode })
}

// Same guard as thread_ids on PR #348 (codex/r02-2-placement-modes, prepare.rs:259);
// deduplicate once both land. A /proc from another pid namespace names foreign processes.
fn same_pid_namespace() -> Result<(), OwnedListenerError> {
    match std::fs::read_link("/proc/self") {
        Ok(own) if own.to_str() == Some(std::process::id().to_string().as_str()) => Ok(()),
        _ => Err(E::PidNamespace),
    }
}

fn require_procfs(file: &File) -> Result<(), OwnedListenerError> {
    match fstatfs(file) {
        Ok(fs) if fs.f_type == PROC_SUPER_MAGIC => Ok(()),
        _ => Err(E::NotProcfs),
    }
}

/// `Ok(None)` only when the table does not exist.
fn read_table(path: &str, table: Table) -> Result<Option<String>, OwnedListenerError> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(E::TableUnavailable(table)),
    };
    require_procfs(&file)?;
    // procfs reports size zero; cap the bytes actually read (scope.rs:179).
    let mut bytes = Vec::new();
    file.take(MAX_TABLE_BYTES as u64 + 1).read_to_end(&mut bytes)
        .map_err(|_| E::TableUnavailable(table))?;
    if bytes.len() > MAX_TABLE_BYTES {
        return Err(E::TableOversized(table));
    }
    if !bytes.is_ascii() || bytes.contains(&0) {
        return Err(E::TableMalformed(table));
    }
    String::from_utf8(bytes).map(Some).map_err(|_| E::TableMalformed(table))
}

fn socket_inodes(pid: u32) -> Result<BTreeSet<u64>, OwnedListenerError> {
    let directory = File::open(format!("/proc/{pid}/fd")).map_err(|error| {
        if error.kind() == ErrorKind::NotFound || error.raw_os_error() == Some(Errno::SRCH.raw_os_error()) {
            E::ChildGone
        } else {
            E::DescriptorsUnavailable
        }
    })?;
    require_procfs(&directory)?;
    let mut entries = Dir::read_from(&directory).map_err(|_| E::DescriptorsUnavailable)?;
    let (mut seen, mut inodes) = (0usize, BTreeSet::new());
    while let Some(entry) = entries.read() {
        let entry = entry.map_err(|_| E::DescriptorsUnavailable)?;
        let name = entry.file_name();
        if matches!(name.to_bytes(), b"." | b"..") {
            continue;
        }
        seen += 1;
        if seen > MAX_DESCRIPTORS {
            return Err(E::TooManyDescriptors);
        }
        match readlinkat(&directory, name, Vec::new()) {
            Ok(link) => inodes.extend(socket_inode(link.to_bytes())),
            // Closed between listing and reading: not held.
            Err(Errno::NOENT) => {}
            Err(_) => return Err(E::DescriptorsUnavailable),
        }
    }
    Ok(inodes)
}

/// Whole-link match of `socket:[<decimal>]`; never a substring.
fn socket_inode(link: &[u8]) -> Option<u64> {
    let digits = link.strip_prefix(b"socket:[")?.strip_suffix(b"]")?;
    std::str::from_utf8(digits).ok().and_then(decimal).filter(|&inode| inode != 0)
}

fn decimal(text: &str) -> Option<u64> {
    if text.is_empty() || text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

// Kernel output is fixed-width uppercase hex; `from_str_radix` alone would accept `+`.
fn hex(text: &str, len: usize) -> Option<u64> {
    if text.len() != len || !text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'A'..=b'F')) {
        return None;
    }
    // IPv6 addresses are validated, never decoded: any tcp6 listener refuses.
    if len > 16 { Some(0) } else { u64::from_str_radix(text, 16).ok() }
}

fn endpoint(text: &str, address_len: usize) -> Option<(u64, u16)> {
    let (address, port) = text.split_once(':')?;
    Some((hex(address, address_len)?, hex(port, 4)? as u16))
}

struct Candidate {
    loopback_v4: bool,
    uid: u64,
    inode: u64,
}

/// Collects LISTEN rows on `port` in any address; malformed rows refuse the table.
fn listeners(text: &str, table: Table, port: u16, out: &mut Vec<Candidate>) -> Result<(), OwnedListenerError> {
    let malformed = E::TableMalformed(table);
    let address_len = match table { Table::Tcp => 8, Table::Tcp6 => 32 };
    let mut lines = text.lines();
    let mut header = lines.next().ok_or(malformed)?.split_ascii_whitespace();
    if header.next() != Some("sl") || header.next() != Some("local_address") {
        return Err(malformed);
    }
    for (row, line) in lines.enumerate() {
        if row >= MAX_TABLE_ROWS {
            return Err(E::TableOversized(table));
        }
        let fields: Vec<&str> = line.split_ascii_whitespace().take(10).collect();
        let [slot, local, remote, state, _, _, _, uid, _, inode] = fields[..] else {
            return Err(malformed);
        };
        let slot_ok = slot.strip_suffix(':').and_then(decimal).is_some();
        let (Some((address, local_port)), Some(_), Some(_), Some(uid), Some(inode), true) = (
            endpoint(local, address_len), endpoint(remote, address_len), hex(state, 2),
            decimal(uid), decimal(inode), slot_ok,
        ) else {
            return Err(malformed);
        };
        if state == TCP_LISTEN && local_port == port {
            // The table prints the network-order address as a native integer.
            let loopback_v4 = table == Table::Tcp && (address as u32).to_ne_bytes() == [127, 0, 0, 1];
            out.push(Candidate { loopback_v4, uid, inode });
        }
    }
    Ok(())
}

/// Pure decision. Precedence: table errors, listener count, bind, ownership.
fn decide(tcp: &str, tcp6: Option<&str>, port: u16, uid: u64, owned: &BTreeSet<u64>) -> Result<u64, OwnedListenerError> {
    let mut found = Vec::new();
    listeners(tcp, Table::Tcp, port, &mut found)?;
    if let Some(tcp6) = tcp6 {
        listeners(tcp6, Table::Tcp6, port, &mut found)?;
    }
    let [only] = &found[..] else {
        return Err(if found.is_empty() { E::NoListener } else { E::MultipleListeners });
    };
    if !only.loopback_v4 {
        return Err(E::NotLoopback);
    }
    if only.uid != uid || !owned.contains(&only.inode) {
        return Err(E::NotOwned);
    }
    Ok(only.inode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::{Ipv4Addr, TcpListener};

    const V4_HEAD: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode                                                     ";
    const V6_HEAD: &str = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode";
    const TAIL: &str = "00000000:00000000 00:00000000 00000000  1000        0";

    fn v4(octets: [u8; 4], port: u16, state: &str, inode: u64) -> String {
        format!("   0: {}:{port:04X} 00000000:0000 {state} {TAIL} {inode} 1 0000000000000000 100 0 0 10 0      ", v4_hex(octets))
    }
    fn v6(address: &str, port: u16, inode: u64) -> String {
        format!("   0: {address}:{port:04X} 00000000000000000000000000000000:0000 0A {TAIL} {inode} 1 0000000000000000 100 0 0 10 0")
    }
    fn table(head: &str, rows: &[String]) -> String {
        std::iter::once(head.to_owned()).chain(rows.iter().cloned()).collect::<Vec<_>>().join("\n") + "\n"
    }
    fn owned(inodes: &[u64]) -> BTreeSet<u64> {
        inodes.iter().copied().collect()
    }
    // Native-integer rendering: 0100007F on little-endian hosts, as observed on x86_64.
    fn v4_hex(octets: [u8; 4]) -> String {
        format!("{:08X}", u32::from_ne_bytes(octets))
    }
    const LO: [u8; 4] = [127, 0, 0, 1];
    const ANY: [u8; 4] = [0; 4];
    const P: u16 = 0xA2E1;

    fn run(v4_rows: &[String], v6_rows: &[String], inodes: &[u64]) -> Result<u64, OwnedListenerError> {
        decide(&table(V4_HEAD, v4_rows), Some(&table(V6_HEAD, v6_rows)), P, 1000, &owned(inodes))
    }

    #[test]
    fn single_owned_loopback_listener_is_accepted() {
        let rows = [v4([127, 0, 0, 53], 0x35, "0A", 9), v4(LO, P, "0A", 245574), v4(ANY, 0x1F90, "0A", 7)];
        assert_eq!(run(&rows, &[v6(&"0".repeat(32), 0x277, 8)], &[3, 245574]), Ok(245574));
    }

    #[test]
    fn absent_tcp6_table_means_no_ipv6_listener() {
        let v4_rows = [v4(LO, P, "0A", 245574)];
        assert_eq!(decide(&table(V4_HEAD, &v4_rows), None, P, 1000, &owned(&[245574])), Ok(245574));
        assert_eq!(decide(&table(V4_HEAD, &v4_rows), None, P, 1000, &owned(&[1])), Err(E::NotOwned));
        // A socket of another user refuses even when its inode is among the child's descriptors.
        assert_eq!(decide(&table(V4_HEAD, &v4_rows), None, P, 1001, &owned(&[245574])), Err(E::NotOwned));
    }

    #[test]
    fn missing_or_non_listening_sockets_refuse() {
        assert_eq!(run(&[], &[], &[1]), Err(E::NoListener));
        let rows = [v4(LO, P, "01", 1), v4(LO, P, "06", 0), v4(LO, P + 1, "0A", 1)];
        assert_eq!(run(&rows, &[], &[1]), Err(E::NoListener));
    }

    #[test]
    fn second_listener_on_port_refuses() {
        let loopback = v4(LO, P, "0A", 1);
        assert_eq!(run(&[loopback.clone(), v4(LO, P, "0A", 2)], &[], &[1, 2]), Err(E::MultipleListeners));
        assert_eq!(run(&[loopback.clone(), v4(ANY, P, "0A", 2)], &[], &[1, 2]), Err(E::MultipleListeners));
        assert_eq!(run(&[loopback.clone(), loopback.clone()], &[], &[1]), Err(E::MultipleListeners));
        assert_eq!(run(&[loopback], &[v6(&"0".repeat(32), P, 2)], &[1, 2]), Err(E::MultipleListeners));
    }

    #[test]
    fn every_bind_other_than_ipv4_loopback_refuses() {
        for octets in [ANY, [127, 0, 0, 2], [1, 0, 0, 127], [192, 168, 0, 1]] {
            assert_eq!(run(&[v4(octets, P, "0A", 1)], &[], &[1]), Err(E::NotLoopback), "{octets:?}");
        }
        let unspecified = "0".repeat(32);
        let v6_loopback = "00000000000000000000000001000000";
        let mapped = "0000000000000000FFFF00000100007F";
        for address in [unspecified.as_str(), v6_loopback, mapped] {
            assert_eq!(run(&[], &[v6(address, P, 1)], &[1]), Err(E::NotLoopback), "{address}");
        }
    }

    #[test]
    fn foreign_inode_refuses() {
        assert_eq!(run(&[v4(LO, P, "0A", 5)], &[], &[4, 6]), Err(E::NotOwned));
        assert_eq!(run(&[v4(LO, P, "0A", 0)], &[], &[1]), Err(E::NotOwned));
        assert_eq!(run(&[v4(LO, P, "0A", 5)], &[], &[]), Err(E::NotOwned));
    }

    #[test]
    fn malformed_tables_refuse_before_any_listener_decision() {
        let (good, lo) = (v4(LO, P, "0A", 1), v4_hex(LO));
        let bad_rows = [
            good.replace(&lo, &lo.to_lowercase()),
            good.replace(":A2E1", ":+2E1"),
            good.replace(&lo, &lo[1..]),
            good.replace(&format!("{lo}:"), &lo),
            good.replace("   0:", "   0"),
            good.replace("   0:", "  x0:"),
            good.replace(" 1000 ", " -1 "),
            format!("   0: {lo}:{P:04X} 00000000:0000 0A {TAIL} +1 1 0"),
            good.replace(" 0A ", " 0AA "),
            format!("   0: {lo}:A2E1"),
            String::new(),
        ];
        for row in &bad_rows {
            assert_eq!(run(&[good.clone(), row.clone()], &[], &[1]), Err(E::TableMalformed(Table::Tcp)), "{row:?}");
        }
        assert_eq!(decide("", Some(&table(V6_HEAD, &[])), P, 1000, &owned(&[1])), Err(E::TableMalformed(Table::Tcp)));
        assert_eq!(decide(&table("sl local", std::slice::from_ref(&good)), Some(&table(V6_HEAD, &[])), P, 1000, &owned(&[1])),
            Err(E::TableMalformed(Table::Tcp)));
        // A v4-width address in tcp6 is malformed even with a valid owned v4 listener.
        assert_eq!(run(&[good], &[v6(&lo, P, 2)], &[1]), Err(E::TableMalformed(Table::Tcp6)));
    }

    #[test]
    fn row_cap_refuses_instead_of_truncating() {
        let rows = vec![v4(LO, 1, "01", 0); MAX_TABLE_ROWS + 1];
        assert_eq!(run(&rows, &[], &[]), Err(E::TableOversized(Table::Tcp)));
    }

    #[test]
    fn descriptor_links_match_whole_socket_names_only() {
        assert_eq!(socket_inode(b"socket:[245574]"), Some(245574));
        for link in [&b"socket:[245574] "[..], b"xsocket:[1]", b"socket:[+1]", b"socket:[]", b"socket:[0]",
            b"pipe:[5]", b"socket:[1", b"socket:[99999999999999999999999]", b"/tmp/socket:[1]"] {
            assert_eq!(socket_inode(link), None, "{link:?}");
        }
    }

    #[test]
    fn invalid_requests_refuse() {
        assert_eq!(prove_owned_listener(0, 1), Err(E::InvalidRequest));
        assert_eq!(prove_owned_listener(1, 0), Err(E::InvalidRequest));
        assert_eq!(prove_owned_listener(u32::MAX, 1), Err(E::InvalidRequest));
    }

    // Real tables; this test process is the owned PID. The spawned-child case
    // is in tests/owned_listener.rs.
    #[test]
    fn own_loopback_listener_is_proven_from_real_proc() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert_eq!(prove_owned_listener(std::process::id(), port).map(|proof| proof.port()), Ok(port));
        // Repeated proofs of the same socket are equal; a new socket on the same port is not.
        let first = prove_owned_listener(std::process::id(), port).unwrap();
        assert_eq!(prove_owned_listener(std::process::id(), port), Ok(first));
        let first = prove_owned_listener(std::process::id(), port).unwrap();
        drop(listener);
        // A concurrent test's child, forked but not yet exec'd, may briefly
        // hold a copy of the socket; it closes on exec.
        let pause = || std::thread::sleep(std::time::Duration::from_millis(10));
        let replacement = (0..100).find_map(|_| TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(|_| pause()).ok())
            .expect("rebind the freed port");
        assert_ne!(prove_owned_listener(std::process::id(), port), Ok(first));
        drop(replacement);
        let gone = (0..100).any(|_| {
            pause();
            prove_owned_listener(std::process::id(), port) == Err(E::NoListener)
        });
        assert!(gone, "{:?}", prove_owned_listener(std::process::id(), port));
    }

    #[test]
    fn unavailable_or_non_procfs_tables_refuse() {
        assert_eq!(read_table("/proc/net/absent-table", Table::Tcp6), Ok(None));
        assert_eq!(read_table("/dev/null", Table::Tcp), Err(E::NotProcfs));
    }
}
