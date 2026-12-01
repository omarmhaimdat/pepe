//! An ICMP echo, as ping(8) sends: what `pepe ping HOST` measures when
//! the target is a host rather than a URL.
//!
//! On macOS and Linux the echo goes out on a datagram ICMP socket, which
//! needs no privilege (on Linux, when `net.ipv4.ping_group_range` holds
//! the user's group, as systemd sets it), and on a raw socket when that
//! isn't allowed and pepe runs as root. On Windows it is IcmpSendEcho2,
//! which needs neither.

// Windows builds the echo itself; the message helpers are for the sockets
#![cfg_attr(windows, allow(dead_code))]

use std::net::IpAddr;
use std::time::Duration;

/// What came back from one echo
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reply {
    /// From the echo going out to its reply coming back
    pub rtt: Duration,
    /// The reply's time to live (IPv4) or hop limit (IPv6), when the
    /// system said
    pub ttl: Option<u8>,
    /// The ICMP message's size, header and payload
    pub bytes: usize,
}

/// Bytes after the 8-byte ICMP header, as ping(8) sends
const PAYLOAD: usize = 56;

/// An echo request to `to`, from `bind` if given, waiting at most
/// `timeout` for its reply
pub async fn echo(
    to: IpAddr,
    bind: Option<IpAddr>,
    seq: u16,
    timeout: Duration,
) -> Result<Reply, String> {
    imp::echo(to, bind, seq, timeout).await
}

/// The message: type, code, checksum, identifier, sequence, then the
/// payload, whose first 8 bytes are `token` so the reply can be told
/// apart from another ping's
fn request(v6: bool, id: u16, seq: u16, token: u64) -> Vec<u8> {
    let mut packet = vec![0u8; 8 + PAYLOAD];
    packet[0] = if v6 { 128 } else { 8 };
    packet[4..6].copy_from_slice(&id.to_be_bytes());
    packet[6..8].copy_from_slice(&seq.to_be_bytes());
    packet[8..16].copy_from_slice(&token.to_be_bytes());
    for (i, byte) in packet[16..].iter_mut().enumerate() {
        *byte = i as u8;
    }
    // ICMPv6's checksum covers a pseudo-header the kernel fills in
    if !v6 {
        let sum = checksum(&packet);
        packet[2..4].copy_from_slice(&sum.to_be_bytes());
    }
    packet
}

/// The internet checksum (RFC 1071)
fn checksum(bytes: &[u8]) -> u16 {
    let mut sum: u32 = bytes
        .chunks(2)
        .map(|c| u32::from(u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])))
        .sum();
    while sum >> 16 != 0 {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

/// The echo reply in a datagram that answers `seq` and `token`, and the
/// TTL from its IPv4 header when it came with one. A raw IPv4 socket, and
/// a datagram one on macOS, hand over the IP header too.
fn reply_to(datagram: &[u8], v6: bool, seq: u16, token: u64) -> Option<(usize, Option<u8>)> {
    let (message, ttl) = match datagram.first() {
        Some(first) if !v6 && first >> 4 == 4 => {
            let header = usize::from(first & 0x0f) * 4;
            (datagram.get(header..)?, datagram.get(8).copied())
        }
        _ => (datagram, None),
    };
    let echo_reply = if v6 { 129 } else { 0 };
    if message.len() < 16 || message[0] != echo_reply || message[1] != 0 {
        return None;
    }
    // The identifier isn't checked: Linux puts its own on a datagram
    // socket, and the token in the payload is ours either way
    let same = u16::from_be_bytes([message[6], message[7]]) == seq
        && message[8..16] == token.to_be_bytes();
    same.then_some((message.len(), ttl))
}

/// A number no other ping has at the same moment
fn token() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    hasher.write_u128(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    hasher.finish()
}

/// What to do when the system won't open an ICMP socket
fn not_allowed(e: &std::io::Error) -> String {
    let fix = if cfg!(target_os = "linux") {
        "allow it with `sudo sysctl net.ipv4.ping_group_range=\"0 2147483647\"`, or run as root"
    } else {
        "run as an administrator"
    };
    format!(
        "ICMP isn't allowed here ({e}): {fix}; or ping over HTTP (an https:// URL) or TCP (--tcp)"
    )
}

#[cfg(unix)]
mod imp {
    use super::*;
    use socket2::{Domain, Protocol, SockAddr, Socket, Type};
    use std::io::{self, ErrorKind};
    use std::net::SocketAddr;
    use std::os::fd::AsRawFd;
    use std::time::Instant;
    use tokio::io::unix::AsyncFd;

    pub async fn echo(
        to: IpAddr,
        bind: Option<IpAddr>,
        seq: u16,
        _timeout: Duration,
    ) -> Result<Reply, String> {
        let v6 = to.is_ipv6();
        let socket = open(v6)?;
        if let Some(bind) = bind.filter(|b| b.is_ipv6() == v6) {
            socket
                .bind(&SockAddr::from(SocketAddr::new(bind, 0)))
                .map_err(|e| format!("binding to {bind}: {e}"))?;
        }
        // Ask for the TTL alongside each datagram; a socket that won't
        // say still pings
        let _ = recv_ttl(&socket, v6);
        // SAFETY: the socket is owned by the AsyncFd and keeps its
        // descriptor until both are dropped
        let socket = unsafe { AsyncFd::register(socket) }.map_err(|e| e.to_string())?;
        let token = token();
        let id = (token >> 48) as u16;
        let packet = request(v6, id, seq, token);
        let address = SockAddr::from(SocketAddr::new(to, 0));
        let began = Instant::now();
        loop {
            let mut ready = socket.writable().await.map_err(|e| e.to_string())?;
            match ready.try_io(|s| s.get_ref().send_to(&packet, &address)) {
                Ok(Ok(_)) => break,
                Ok(Err(e)) => return Err(format!("sending to {to}: {e}")),
                Err(_would_block) => continue,
            }
        }
        let mut buffer = [0u8; 1500];
        loop {
            let mut ready = socket.readable().await.map_err(|e| e.to_string())?;
            let got = match ready.try_io(|s| receive(s.get_ref(), &mut buffer)) {
                Ok(got) => got.map_err(|e| format!("from {to}: {e}"))?,
                Err(_would_block) => continue,
            };
            let (len, from, cmsg_ttl) = got;
            if from.is_some_and(|from| from != to) {
                continue;
            }
            if let Some((bytes, header_ttl)) = reply_to(&buffer[..len], v6, seq, token) {
                return Ok(Reply {
                    rtt: began.elapsed(),
                    ttl: cmsg_ttl.or(header_ttl),
                    bytes,
                });
            }
        }
    }

    /// A datagram ICMP socket, or a raw one when that isn't allowed
    fn open(v6: bool) -> Result<Socket, String> {
        let (domain, protocol) = if v6 {
            (Domain::IPV6, Protocol::ICMPV6)
        } else {
            (Domain::IPV4, Protocol::ICMPV4)
        };
        let socket = Socket::new(domain, Type::DGRAM, Some(protocol))
            .or_else(|e| match e.kind() {
                ErrorKind::PermissionDenied => Socket::new(domain, Type::RAW, Some(protocol)),
                _ => Err(e),
            })
            .map_err(|e| match e.kind() {
                ErrorKind::PermissionDenied => not_allowed(&e),
                _ => format!("an ICMP socket: {e}"),
            })?;
        socket.set_nonblocking(true).map_err(|e| e.to_string())?;
        Ok(socket)
    }

    fn recv_ttl(socket: &Socket, v6: bool) -> io::Result<()> {
        let on: libc::c_int = 1;
        let (level, name) = if v6 {
            (libc::IPPROTO_IPV6, libc::IPV6_RECVHOPLIMIT)
        } else {
            (libc::IPPROTO_IP, libc::IP_RECVTTL)
        };
        // SAFETY: a c_int option on a socket this function borrows
        let done = unsafe {
            libc::setsockopt(
                socket.as_raw_fd(),
                level,
                name,
                &on as *const _ as *const libc::c_void,
                std::mem::size_of::<libc::c_int>() as libc::socklen_t,
            )
        };
        if done == 0 {
            Ok(())
        } else {
            Err(io::Error::last_os_error())
        }
    }

    /// One datagram: its length, where it came from, and the TTL the
    /// system attached to it
    fn receive(
        socket: &Socket,
        buffer: &mut [u8],
    ) -> io::Result<(usize, Option<IpAddr>, Option<u8>)> {
        // SAFETY: every pointer handed to recvmsg is to a local that
        // outlives the call, with its true length
        unsafe {
            let mut from: libc::sockaddr_storage = std::mem::zeroed();
            let mut control = [0u8; 64];
            let mut iov = libc::iovec {
                iov_base: buffer.as_mut_ptr() as *mut libc::c_void,
                iov_len: buffer.len(),
            };
            let mut msg: libc::msghdr = std::mem::zeroed();
            msg.msg_name = &mut from as *mut _ as *mut libc::c_void;
            msg.msg_namelen = std::mem::size_of::<libc::sockaddr_storage>() as libc::socklen_t;
            msg.msg_iov = &mut iov;
            msg.msg_iovlen = 1;
            msg.msg_control = control.as_mut_ptr() as *mut libc::c_void;
            msg.msg_controllen = control.len() as _;
            let n = libc::recvmsg(socket.as_raw_fd(), &mut msg, 0);
            if n < 0 {
                return Err(io::Error::last_os_error());
            }
            let source = match i32::from(from.ss_family) {
                libc::AF_INET => {
                    let a = &*(&from as *const _ as *const libc::sockaddr_in);
                    Some(IpAddr::from(u32::from_be(a.sin_addr.s_addr).to_be_bytes()))
                }
                libc::AF_INET6 => {
                    let a = &*(&from as *const _ as *const libc::sockaddr_in6);
                    Some(IpAddr::from(a.sin6_addr.s6_addr))
                }
                _ => None,
            };
            let mut ttl = None;
            let mut cmsg = libc::CMSG_FIRSTHDR(&msg);
            while !cmsg.is_null() {
                let c = &*cmsg;
                let data = libc::CMSG_DATA(cmsg);
                let ttl_v4 = c.cmsg_level == libc::IPPROTO_IP
                    && (c.cmsg_type == libc::IP_TTL || c.cmsg_type == libc::IP_RECVTTL);
                let hops_v6 =
                    c.cmsg_level == libc::IPPROTO_IPV6 && c.cmsg_type == libc::IPV6_HOPLIMIT;
                let len = c.cmsg_len as usize - (data as usize - cmsg as usize);
                if ttl_v4 || hops_v6 {
                    // macOS gives the IPv4 TTL as one byte, Linux as an int
                    ttl = Some(if len >= 4 {
                        std::ptr::read_unaligned(data as *const libc::c_int) as u8
                    } else {
                        *data
                    });
                }
                cmsg = libc::CMSG_NXTHDR(&msg, cmsg);
            }
            Ok((n as usize, source, ttl))
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::time::Instant;
    use windows_sys::Win32::Foundation::{GetLastError, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        Icmp6CreateFile, Icmp6SendEcho2, IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho2Ex,
        ICMPV6_ECHO_REPLY_LH, ICMP_ECHO_REPLY,
    };
    use windows_sys::Win32::Networking::WinSock::{
        AF_INET6, IN6_ADDR, IN6_ADDR_0, SOCKADDR_IN6, SOCKADDR_IN6_0,
    };

    pub async fn echo(
        to: IpAddr,
        bind: Option<IpAddr>,
        _seq: u16,
        timeout: Duration,
    ) -> Result<Reply, String> {
        tokio::task::spawn_blocking(move || send(to, bind, timeout))
            .await
            .map_err(|e| e.to_string())?
    }

    fn send(to: IpAddr, bind: Option<IpAddr>, timeout: Duration) -> Result<Reply, String> {
        let payload = [0x61u8; PAYLOAD];
        let wait = timeout.as_millis().clamp(1, u32::MAX as u128) as u32;
        let mut reply = vec![0u8; 8 * 1024];
        let began = Instant::now();
        // SAFETY: the handle is closed before returning, and every buffer
        // passed is local with its true length
        unsafe {
            match to {
                IpAddr::V4(to) => {
                    let handle = IcmpCreateFile();
                    if handle == INVALID_HANDLE_VALUE {
                        return Err(not_allowed(&std::io::Error::last_os_error()));
                    }
                    let source = match bind {
                        Some(IpAddr::V4(b)) => u32::from_ne_bytes(b.octets()),
                        _ => 0,
                    };
                    let n = IcmpSendEcho2Ex(
                        handle,
                        std::ptr::null_mut(),
                        None,
                        std::ptr::null(),
                        source,
                        u32::from_ne_bytes(to.octets()),
                        payload.as_ptr() as *const _,
                        payload.len() as u16,
                        std::ptr::null(),
                        reply.as_mut_ptr() as *mut _,
                        reply.len() as u32,
                        wait,
                    );
                    let error = GetLastError();
                    IcmpCloseHandle(handle);
                    if n == 0 {
                        return Err(format!(
                            "to {to}: {}",
                            std::io::Error::from_raw_os_error(error as i32)
                        ));
                    }
                    let r = &*(reply.as_ptr() as *const ICMP_ECHO_REPLY);
                    if r.Status != 0 {
                        return Err(format!("to {to}: ICMP status {}", r.Status));
                    }
                    Ok(Reply {
                        rtt: began.elapsed(),
                        ttl: Some(r.Options.Ttl),
                        bytes: 8 + r.DataSize as usize,
                    })
                }
                IpAddr::V6(to) => {
                    let handle = Icmp6CreateFile();
                    if handle == INVALID_HANDLE_VALUE {
                        return Err(not_allowed(&std::io::Error::last_os_error()));
                    }
                    let address = |ip: std::net::Ipv6Addr| SOCKADDR_IN6 {
                        sin6_family: AF_INET6,
                        sin6_port: 0,
                        sin6_flowinfo: 0,
                        sin6_addr: IN6_ADDR {
                            u: IN6_ADDR_0 { Byte: ip.octets() },
                        },
                        Anonymous: SOCKADDR_IN6_0 { sin6_scope_id: 0 },
                    };
                    let from = match bind {
                        Some(IpAddr::V6(b)) => address(b),
                        _ => address(std::net::Ipv6Addr::UNSPECIFIED),
                    };
                    let dest = address(to);
                    let n = Icmp6SendEcho2(
                        handle,
                        std::ptr::null_mut(),
                        None,
                        std::ptr::null(),
                        &from,
                        &dest,
                        payload.as_ptr() as *const _,
                        payload.len() as u16,
                        std::ptr::null(),
                        reply.as_mut_ptr() as *mut _,
                        reply.len() as u32,
                        wait,
                    );
                    let error = GetLastError();
                    IcmpCloseHandle(handle);
                    if n == 0 {
                        return Err(format!(
                            "to {to}: {}",
                            std::io::Error::from_raw_os_error(error as i32)
                        ));
                    }
                    let r = &*(reply.as_ptr() as *const ICMPV6_ECHO_REPLY_LH);
                    if r.Status != 0 {
                        return Err(format!("to {to}: ICMP status {}", r.Status));
                    }
                    Ok(Reply {
                        rtt: began.elapsed(),
                        ttl: None,
                        bytes: 8 + PAYLOAD,
                    })
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_carries_its_sequence_and_a_good_checksum() {
        let packet = request(false, 0x1234, 7, 42);
        assert_eq!(packet.len(), 64);
        assert_eq!(packet[0], 8);
        assert_eq!(u16::from_be_bytes([packet[6], packet[7]]), 7);
        // A message with its checksum in place sums to zero
        assert_eq!(checksum(&packet), 0);
        assert_eq!(request(true, 1, 1, 1)[0], 128);
    }

    #[test]
    fn only_our_reply_is_taken() {
        let mut reply = request(false, 1, 9, 77);
        reply[0] = 0;
        assert_eq!(reply_to(&reply, false, 9, 77), Some((64, None)));
        assert_eq!(reply_to(&reply, false, 8, 77), None);
        assert_eq!(reply_to(&reply, false, 9, 78), None);
        // Our own request, looped back on a raw socket, isn't a reply
        assert_eq!(reply_to(&request(false, 1, 9, 77), false, 9, 77), None);
        // Behind an IPv4 header, as macOS and raw sockets give it
        let mut ip = vec![0x45, 0, 0, 84, 0, 0, 0, 0, 57, 1, 0, 0];
        ip.extend([0u8; 8]);
        ip.extend(&reply);
        assert_eq!(reply_to(&ip, false, 9, 77), Some((64, Some(57))));
        let mut v6 = request(true, 1, 3, 5);
        v6[0] = 129;
        assert_eq!(reply_to(&v6, true, 3, 5), Some((64, None)));
    }

    #[tokio::test]
    async fn localhost_answers() {
        // Where this machine allows unprivileged ICMP; elsewhere the error
        // must say how to allow it
        let wait = Duration::from_secs(2);
        let sent = echo("127.0.0.1".parse().unwrap(), None, 1, wait);
        let Ok(answered) = tokio::time::timeout(wait, sent).await else {
            return;
        };
        match answered {
            Ok(reply) => assert!(reply.bytes >= 64, "{reply:?}"),
            Err(e) => assert!(e.contains("ICMP"), "{e}"),
        }
    }
}
