//! Read-only NTP client. The caller runs blocking I/O on a worker thread.
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SERVERS: [&str; 2] = ["time.cloudflare.com", "time.windows.com"];
const IO_TIMEOUT: Duration = Duration::from_millis(3500);
const MAX_RTT: Duration = Duration::from_secs(3);
const UNIX_EPOCH_NTP: u64 = 2_208_988_800 << 32;
const TICKS_PER_SECOND: i128 = 10_000_000;

// NTP uses a 32-bit seconds field followed by a 32-bit fraction.
fn fixed(d: Duration) -> u64 {
    (d.as_secs() << 32) | ((u64::from(d.subsec_nanos()) << 32) / 1_000_000_000)
}

fn correction(packet: &[u8], t1: u64, elapsed: Duration) -> Option<i64> {
    if packet.len() < 48
        || packet[0] & 7 != 4
        || !matches!((packet[0] >> 3) & 7, 3 | 4)
        || packet[0] >> 6 == 3
        || !(1..=15).contains(&packet[1])
        || elapsed > MAX_RTT
        || packet[24..32] != t1.to_be_bytes()
    {
        return None;
    }

    let t2 = u64::from_be_bytes(packet[32..40].try_into().ok()?);
    let t3 = u64::from_be_bytes(packet[40..48].try_into().ok()?);
    // Modular subtraction also rejects backwards timestamps. Allow a small
    // margin for clock granularity on otherwise very short round trips.
    if t2 == 0 || t3 == 0 || t3.wrapping_sub(t2) > fixed(elapsed + Duration::from_millis(1)) {
        return None;
    }
    let t4 = t1.wrapping_add(fixed(elapsed));
    // Signed modular differences stay valid across the 2036 era rollover
    // when client and server clocks are less than half an era apart.
    let sum = i128::from(t2.wrapping_sub(t1) as i64) + i128::from(t3.wrapping_sub(t4) as i64);
    // Average the two differences and round once to the nearest 100 ns.
    let ticks = (sum * TICKS_PER_SECOND + (sum.signum() << 32)) / (2_i128 << 32);
    i64::try_from(ticks).ok()
}

fn exchange(server: SocketAddr, timeout: Duration) -> Option<i64> {
    let local = if server.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(local).ok()?;
    socket.set_write_timeout(Some(timeout)).ok()?;
    socket.connect(server).ok()?;

    let mut request = [0_u8; 48];
    request[0] = 0x23;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
    let t1 = UNIX_EPOCH_NTP.wrapping_add(fixed(now));
    request[40..48].copy_from_slice(&t1.to_be_bytes());
    let mut reply = [0_u8; 1024];
    let start = Instant::now();
    if socket.send(&request).ok()? != request.len() {
        return None;
    }
    socket
        .set_read_timeout(Some(timeout.checked_sub(start.elapsed())?))
        .ok()?;
    let n = socket.recv(&mut reply).ok()?;
    correction(&reply[..n], t1, start.elapsed())
}

fn query_servers(probe: impl FnMut(&str) -> Option<i64>) -> Option<i64> {
    SERVERS.into_iter().find_map(probe)
}

fn query_addresses(
    addresses: impl Iterator<Item = SocketAddr>,
    mut probe: impl FnMut(SocketAddr, Duration) -> Option<i64>,
) -> Option<i64> {
    // Prefer IPv4 but reserve time for a second family on dual-stack hosts.
    let mut v4 = None;
    let mut v6 = None;
    for addr in addresses {
        if addr.is_ipv4() {
            v4.get_or_insert(addr);
        } else {
            v6.get_or_insert(addr);
        }
    }
    match (v4, v6) {
        (Some(a), Some(b)) => {
            let start = Instant::now();
            probe(a, IO_TIMEOUT / 2).or_else(|| probe(b, IO_TIMEOUT.checked_sub(start.elapsed())?))
        }
        _ => probe(v4.or(v6)?, IO_TIMEOUT),
    }
}

/// Return the display correction in 100 ns ticks. Never set the system clock.
pub fn query() -> Option<i64> {
    query_servers(|host| query_addresses((host, 123).to_socket_addrs().ok()?, exchange))
}

/// A resume or system clock change invalidates both successful and failed replies.
/// Otherwise return the display correction and seconds until the next attempt.
pub fn apply(
    request_revision: i32,
    current_revision: i32,
    correction: Option<i64>,
) -> Option<(i64, i32)> {
    if request_revision != current_revision {
        return None;
    }
    Some(match correction {
        Some(ticks) => (ticks, 1800),
        None => (0, 300),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reply(t1: u64, t2: u64, t3: u64) -> [u8; 48] {
        let mut p = [0; 48];
        p[0] = 0x24;
        p[1] = 2;
        p[24..32].copy_from_slice(&t1.to_be_bytes());
        p[32..40].copy_from_slice(&t2.to_be_bytes());
        p[40..48].copy_from_slice(&t3.to_be_bytes());
        p
    }

    #[test]
    fn signed_offsets_include_server_processing_and_round_to_ticks() {
        let t = UNIX_EPOCH_NTP;
        let rx = t + fixed(Duration::from_millis(1250));
        let tx = t + fixed(Duration::from_millis(1500));
        let p = reply(t, rx, tx);
        assert_eq!(
            correction(&p, t, Duration::from_millis(500)),
            Some(11_250_000)
        );
        let earlier = t - fixed(Duration::from_millis(500));
        let p = reply(t, earlier, earlier);
        assert_eq!(
            correction(&p, t, Duration::from_millis(250)),
            Some(-6_250_000)
        );
        let tick = fixed(Duration::from_nanos(100));
        for (time, expected) in [(t - tick, -1), (t + tick, 1)] {
            assert_eq!(
                correction(&reply(t, time, time), t, Duration::ZERO),
                Some(expected)
            );
        }
    }

    #[test]
    fn calculation_survives_ntp_era_rollover() {
        let t1 = UNIX_EPOCH_NTP.wrapping_add(fixed(Duration::from_millis(2_085_978_495_750)));
        let t2 = t1.wrapping_add(fixed(Duration::from_millis(125)));
        let t3 = t1.wrapping_add(fixed(Duration::from_millis(375)));
        assert!(t3 < t2);
        assert_eq!(
            correction(&reply(t1, t2, t3), t1, Duration::from_millis(500)),
            Some(0)
        );
    }

    #[test]
    fn validates_origin_header_timestamps_and_deadline() {
        let t = UNIX_EPOCH_NTP;
        let p = reply(t, t, t);
        assert!(correction(&p, t, MAX_RTT).is_some());
        assert_eq!(correction(&p, t, Duration::from_millis(3001)), None);
        assert_eq!(correction(&p[..47], t, Duration::ZERO), None);
        assert_eq!(correction(&p, t + 1, Duration::ZERO), None);
        for (index, value) in [(0, 0x23), (0, 0xe4), (0, 0x04), (0, 0x2c), (1, 0), (1, 16)] {
            let mut invalid = p;
            invalid[index] = value;
            assert_eq!(correction(&invalid, t, Duration::ZERO), None);
        }
        for invalid in [reply(t, 0, t), reply(t, t, 0), reply(t, t, t - 1)] {
            assert_eq!(correction(&invalid, t, Duration::ZERO), None);
        }
    }

    #[test]
    fn bounded_server_processing_and_ntp_v3() {
        let t = UNIX_EPOCH_NTP;
        let elapsed = Duration::from_millis(100);
        let mut v3 = reply(t, t, t);
        v3[0] = 0x1c;
        assert_eq!(correction(&v3, t, elapsed), Some(-500_000));
        let invalid = reply(t, t, t + fixed(Duration::from_secs(3600)));
        assert_eq!(correction(&invalid, t, elapsed), None);
    }

    #[test]
    fn ipv6_fallback_shares_the_per_host_budget() {
        let v4: SocketAddr = "127.0.0.1:123".parse().unwrap();
        let v6: SocketAddr = "[::1]:123".parse().unwrap();
        let mut calls = Vec::new();
        let result = query_addresses([v6, v4].into_iter(), |addr, timeout| {
            calls.push(addr);
            assert!(timeout <= IO_TIMEOUT);
            (addr == v6).then_some(17)
        });
        assert_eq!(calls, [v4, v6]);
        assert_eq!(result, Some(17));
    }

    #[test]
    fn server_order_failover_and_early_success() {
        let mut calls = Vec::new();
        let result = query_servers(|host| {
            calls.push(host.to_owned());
            (host == "time.windows.com").then_some(-37)
        });
        assert_eq!(calls, ["time.cloudflare.com", "time.windows.com"]);
        assert_eq!(result, Some(-37));
        let mut attempts = 0;
        let first = query_servers(|_| {
            attempts += 1;
            Some(0)
        });
        assert_eq!(first, Some(0));
        assert_eq!(attempts, 1);
        assert_eq!(query_servers(|_| None), None);
    }

    #[test]
    fn stale_results_do_not_override_a_reset() {
        assert_eq!(apply(7, 8, Some(123)), None);
        assert_eq!(apply(7, 8, None), None);
        assert_eq!(apply(8, 8, Some(-123)), Some((-123, 1800)));
        assert_eq!(apply(8, 8, Some(0)), Some((0, 1800)));
        assert_eq!(apply(8, 8, None), Some((0, 300)));
    }

    #[test]
    fn loopback_udp_exchange_without_external_network() {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket.set_read_timeout(Some(IO_TIMEOUT)).unwrap();
        let address = socket.local_addr().unwrap();
        let responder = std::thread::spawn(move || {
            let mut request = [0; 48];
            let (n, peer) = socket.recv_from(&mut request).unwrap();
            assert_eq!(n, request.len());
            assert_eq!(request[0], 0x23);
            let t1 = u64::from_be_bytes(request[40..48].try_into().unwrap());
            let tx = t1.wrapping_add(1 << 32);
            socket.send_to(&reply(t1, tx, tx), peer).unwrap();
        });
        let result = exchange(address, IO_TIMEOUT);
        responder.join().unwrap();
        assert!((-5_000_000..=10_000_000).contains(&result.unwrap()));
    }
}
