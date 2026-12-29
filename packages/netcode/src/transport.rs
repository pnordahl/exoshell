//! Pluggable non-blocking UDP peer transport and deterministic fault-injecting
//! loopback transport for GGPO/GGRS rollback testing.
//!
//! Both [`UdpPeerSocket`] and [`SimulatedSocket`] perform zero heap allocations
//! inside `send_packet` and `recv_packet` and contain zero floating-point math.

use std::cell::RefCell;
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::rc::Rc;

use crate::protocol::MAX_PACKET_BYTES;

/// Failure returned by a [`PacketTransport`] implementation.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    /// Underlying OS socket I/O failure.
    IoError,
    /// OS security policy or sandbox denied the socket operation (`EPERM`/`EACCES`).
    PermissionDenied,
    /// Payload exceeded [`MAX_PACKET_BYTES`].
    PacketTooLarge,
    /// Fixed-capacity simulated link queue has no free slot.
    QueueFull,
}

/// Non-blocking datagram transport trait modeled after GGRS's `NonBlockingSocket`.
pub trait PacketTransport {
    /// Transmit a raw datagram payload to the connected remote peer.
    fn send_packet(&mut self, data: &[u8]) -> Result<usize, TransportError>;

    /// Poll for a single incoming datagram without blocking.
    ///
    /// Returns `Ok(None)` when no datagram is currently queued.
    fn recv_packet(&mut self, buf: &mut [u8]) -> Result<Option<usize>, TransportError>;
}

/// Real non-blocking peer-to-peer UDP socket backed by [`std::net::UdpSocket`].
pub struct UdpPeerSocket {
    socket: UdpSocket,
    remote_addr: SocketAddr,
}

impl UdpPeerSocket {
    /// Bind a non-blocking UDP socket on `local_addr` targeting `remote_addr`.
    pub fn bind(local_addr: SocketAddr, remote_addr: SocketAddr) -> std::io::Result<Self> {
        let socket = UdpSocket::bind(local_addr)?;
        socket.set_nonblocking(true)?;
        Ok(Self {
            socket,
            remote_addr,
        })
    }

    /// Create two cross-wired non-blocking UDP sockets bound to ephemeral `127.0.0.1:0` ports.
    pub fn pair_loopback() -> std::io::Result<(Self, Self)> {
        let s0 = UdpSocket::bind("127.0.0.1:0")?;
        let s1 = UdpSocket::bind("127.0.0.1:0")?;
        s0.set_nonblocking(true)?;
        s1.set_nonblocking(true)?;
        let addr0 = s0.local_addr()?;
        let addr1 = s1.local_addr()?;
        Ok((
            Self {
                socket: s0,
                remote_addr: addr1,
            },
            Self {
                socket: s1,
                remote_addr: addr0,
            },
        ))
    }

    /// Return the local bound socket address.
    pub fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.socket.local_addr()
    }

    /// Return the configured remote peer socket address.
    #[inline]
    pub fn remote_addr(&self) -> SocketAddr {
        self.remote_addr
    }
}

impl PacketTransport for UdpPeerSocket {
    fn send_packet(&mut self, data: &[u8]) -> Result<usize, TransportError> {
        if data.len() > MAX_PACKET_BYTES {
            return Err(TransportError::PacketTooLarge);
        }
        self.socket
            .send_to(data, self.remote_addr)
            .map_err(|e| match e.kind() {
                ErrorKind::PermissionDenied => TransportError::PermissionDenied,
                _ => TransportError::IoError,
            })
    }

    fn recv_packet(&mut self, buf: &mut [u8]) -> Result<Option<usize>, TransportError> {
        loop {
            match self.socket.recv_from(buf) {
                Ok((len, src)) => {
                    if src == self.remote_addr {
                        return Ok(Some(len));
                    }
                    // Ignore datagrams from unknown sources and keep draining.
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(None),
                Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                    return Err(TransportError::PermissionDenied);
                }
                Err(_) => return Err(TransportError::IoError),
            }
        }
    }
}

/// Deterministic fault-injection parameters for [`SimulatedNetwork`] (integer-only).
///
/// Probabilities are expressed in integer basis points (`0..=10_000`, where
/// `10_000 == 100%` and `500 == 5%`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SimulatedLinkConfig {
    /// Minimum one-way delivery latency in simulation ticks (`0` = same-tick delivery).
    pub base_delay_ticks: u64,
    /// Additional deterministic random jitter (`0..=jitter_ticks`).
    pub jitter_ticks: u64,
    /// Packet drop probability in basis points (`0..=10_000`).
    pub drop_rate_bps: u16,
    /// Packet duplication probability in basis points (`0..=10_000`).
    pub duplicate_rate_bps: u16,
    /// Out-of-order extra delay probability in basis points (`0..=10_000`).
    pub reorder_rate_bps: u16,
    /// Periodic burst-drop cadence in ticks (`0` = disabled).
    pub burst_drop_every_n_ticks: u64,
    /// Duration of each periodic burst-drop blackout window in ticks.
    pub burst_drop_length_ticks: u64,
    /// Deterministic XorShift64 PRNG seed.
    pub seed: u64,
}

impl Default for SimulatedLinkConfig {
    fn default() -> Self {
        Self {
            base_delay_ticks: 0,
            jitter_ticks: 0,
            drop_rate_bps: 0,
            duplicate_rate_bps: 0,
            reorder_rate_bps: 0,
            burst_drop_every_n_ticks: 0,
            burst_drop_length_ticks: 0,
            seed: 0x5EED_C0DE_1234_5678,
        }
    }
}

/// Telemetry counters collected by [`SimulatedNetwork`].
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct NetworkStats {
    /// Total datagrams submitted by both peers.
    pub packets_sent: u64,
    /// Total datagrams delivered to receivers.
    pub packets_delivered: u64,
    /// Total datagrams dropped by loss or burst-blackout injection.
    pub packets_dropped: u64,
    /// Total duplicate datagrams injected.
    pub packets_duplicated: u64,
    /// Total datagrams artificially delayed for out-of-order arrival.
    pub packets_reordered: u64,
}

const IN_FLIGHT_CAP: usize = 256;

#[derive(Copy, Clone, Debug)]
struct InFlightPacket {
    active: bool,
    deliver_at_tick: u64,
    len: usize,
    data: [u8; MAX_PACKET_BYTES],
}

impl InFlightPacket {
    const EMPTY: Self = Self {
        active: false,
        deliver_at_tick: 0,
        len: 0,
        data: [0u8; MAX_PACKET_BYTES],
    };
}

struct Pipe {
    slots: Box<[InFlightPacket]>,
    config: SimulatedLinkConfig,
    rng_state: u64,
    forced_blackout_ticks: u64,
}

impl Pipe {
    fn new(config: SimulatedLinkConfig) -> Self {
        let mut vec = Vec::with_capacity(IN_FLIGHT_CAP);
        for _ in 0..IN_FLIGHT_CAP {
            vec.push(InFlightPacket::EMPTY);
        }
        let seed = if config.seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            config.seed
        };
        Self {
            slots: vec.into_boxed_slice(),
            config,
            rng_state: seed,
            forced_blackout_ticks: 0,
        }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    #[inline]
    fn roll_bps(&mut self, bps: u16) -> bool {
        if bps == 0 {
            return false;
        }
        if bps >= 10_000 {
            return true;
        }
        (self.next_u64() % 10_000) < u64::from(bps)
    }

    fn is_in_burst_blackout(&self, current_tick: u64) -> bool {
        if self.forced_blackout_ticks > 0 {
            return true;
        }
        if self.config.burst_drop_every_n_ticks == 0 || self.config.burst_drop_length_ticks == 0 {
            return false;
        }
        let phase = current_tick % self.config.burst_drop_every_n_ticks;
        phase > 0 && phase <= self.config.burst_drop_length_ticks
    }

    fn enqueue(&mut self, deliver_at_tick: u64, data: &[u8]) -> Result<(), TransportError> {
        for slot in self.slots.iter_mut() {
            if !slot.active {
                slot.active = true;
                slot.deliver_at_tick = deliver_at_tick;
                slot.len = data.len();
                slot.data[..data.len()].copy_from_slice(data);
                return Ok(());
            }
        }
        Err(TransportError::QueueFull)
    }

    fn dequeue_ready(&mut self, current_tick: u64, out: &mut [u8]) -> Option<usize> {
        // Pick the ready slot with the smallest `deliver_at_tick` for deterministic ordering.
        let mut best_idx: Option<usize> = None;
        let mut best_tick = u64::MAX;

        for (i, slot) in self.slots.iter().enumerate() {
            if slot.active
                && slot.deliver_at_tick <= current_tick
                && slot.deliver_at_tick < best_tick
            {
                best_tick = slot.deliver_at_tick;
                best_idx = Some(i);
            }
        }

        if let Some(idx) = best_idx {
            let slot = &mut self.slots[idx];
            let copy_len = slot.len.min(out.len());
            out[..copy_len].copy_from_slice(&slot.data[..copy_len]);
            slot.active = false;
            Some(copy_len)
        } else {
            None
        }
    }
}

struct SimulatedNetworkInner {
    current_tick: u64,
    /// `pipes[0]` carries Peer 0 -> Peer 1; `pipes[1]` carries Peer 1 -> Peer 0.
    pipes: [Pipe; 2],
    stats: NetworkStats,
}

/// Deterministic in-memory 2-peer loopback network with fault injection.
///
/// Pre-allocates its in-flight queues once in [`SimulatedNetwork::new`], ensuring
/// strictly zero heap allocations during steady-state `send_packet`, `recv_packet`,
/// and `advance_tick` calls.
#[derive(Clone)]
pub struct SimulatedNetwork {
    inner: Rc<RefCell<SimulatedNetworkInner>>,
}

impl SimulatedNetwork {
    /// Construct a symmetric simulated 2-peer network and return `(network, peer0_socket, peer1_socket)`.
    pub fn new(config: SimulatedLinkConfig) -> (Self, SimulatedSocket, SimulatedSocket) {
        let mut cfg1 = config;
        cfg1.seed = config
            .seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        Self::new_asymmetric(config, cfg1)
    }

    /// Construct an asymmetric simulated 2-peer network with separate directional link profiles.
    pub fn new_asymmetric(
        p0_to_p1: SimulatedLinkConfig,
        p1_to_p0: SimulatedLinkConfig,
    ) -> (Self, SimulatedSocket, SimulatedSocket) {
        let inner = Rc::new(RefCell::new(SimulatedNetworkInner {
            current_tick: 0,
            pipes: [Pipe::new(p0_to_p1), Pipe::new(p1_to_p0)],
            stats: NetworkStats::default(),
        }));

        let net = Self {
            inner: Rc::clone(&inner),
        };
        let sock0 = SimulatedSocket {
            peer_id: 0,
            inner: Rc::clone(&inner),
        };
        let sock1 = SimulatedSocket { peer_id: 1, inner };
        (net, sock0, sock1)
    }

    /// Advance the simulated network clock by one 60 FPS tick.
    #[inline]
    pub fn advance_tick(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.current_tick = inner.current_tick.saturating_add(1);
        for pipe in &mut inner.pipes {
            if pipe.forced_blackout_ticks > 0 {
                pipe.forced_blackout_ticks -= 1;
            }
        }
    }

    /// Current simulated tick counter.
    #[inline]
    pub fn current_tick(&self) -> u64 {
        self.inner.borrow().current_tick
    }

    /// Inject a temporary blackout dropping all packets transmitted by `sender_peer` (`0` or `1`)
    /// for `duration_ticks`.
    pub fn inject_blackout(&self, sender_peer: usize, duration_ticks: u64) {
        if sender_peer < 2 {
            self.inner.borrow_mut().pipes[sender_peer].forced_blackout_ticks = duration_ticks;
        }
    }

    /// Snapshot of simulated network delivery statistics.
    #[inline]
    pub fn stats(&self) -> NetworkStats {
        self.inner.borrow().stats
    }
}

/// Peer endpoint attached to a [`SimulatedNetwork`].
pub struct SimulatedSocket {
    peer_id: usize,
    inner: Rc<RefCell<SimulatedNetworkInner>>,
}

impl PacketTransport for SimulatedSocket {
    fn send_packet(&mut self, data: &[u8]) -> Result<usize, TransportError> {
        if data.len() > MAX_PACKET_BYTES {
            return Err(TransportError::PacketTooLarge);
        }

        let mut inner = self.inner.borrow_mut();
        let now = inner.current_tick;
        inner.stats.packets_sent = inner.stats.packets_sent.saturating_add(1);

        let pipe = &mut inner.pipes[self.peer_id];
        if pipe.is_in_burst_blackout(now) || pipe.roll_bps(pipe.config.drop_rate_bps) {
            inner.stats.packets_dropped = inner.stats.packets_dropped.saturating_add(1);
            return Ok(data.len());
        }

        let jitter = if pipe.config.jitter_ticks > 0 {
            pipe.next_u64() % (pipe.config.jitter_ticks + 1)
        } else {
            0
        };
        let reordered = pipe.roll_bps(pipe.config.reorder_rate_bps);
        let reorder_extra = if reordered { 2 } else { 0 };
        let deliver_at = now
            .saturating_add(pipe.config.base_delay_ticks)
            .saturating_add(jitter)
            .saturating_add(reorder_extra);

        pipe.enqueue(deliver_at, data)?;

        let duplicate = pipe.roll_bps(pipe.config.duplicate_rate_bps);
        if duplicate {
            let dup_at = deliver_at.saturating_add(1);
            // Best-effort duplicate injection; ignore queue-full for duplicates.
            let _ = pipe.enqueue(dup_at, data);
        }

        if reordered {
            inner.stats.packets_reordered = inner.stats.packets_reordered.saturating_add(1);
        }
        if duplicate {
            inner.stats.packets_duplicated = inner.stats.packets_duplicated.saturating_add(1);
        }

        Ok(data.len())
    }

    fn recv_packet(&mut self, buf: &mut [u8]) -> Result<Option<usize>, TransportError> {
        let mut inner = self.inner.borrow_mut();
        let now = inner.current_tick;
        let rx_pipe_idx = 1 - self.peer_id;
        let ready = inner.pipes[rx_pipe_idx].dequeue_ready(now, buf);
        if ready.is_some() {
            inner.stats.packets_delivered = inner.stats.packets_delivered.saturating_add(1);
        }
        Ok(ready)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simulated_network_respects_delay_and_blackout() {
        let cfg = SimulatedLinkConfig {
            base_delay_ticks: 3,
            ..SimulatedLinkConfig::default()
        };
        let (net, mut s0, mut s1) = SimulatedNetwork::new(cfg);

        s0.send_packet(b"hello").expect("send");
        let mut buf = [0u8; 32];
        assert_eq!(s1.recv_packet(&mut buf).expect("recv"), None);

        net.advance_tick();
        net.advance_tick();
        assert_eq!(s1.recv_packet(&mut buf).expect("recv"), None);

        net.advance_tick();
        let n = s1.recv_packet(&mut buf).expect("recv").expect("arrived");
        assert_eq!(&buf[..n], b"hello");

        net.inject_blackout(0, 2);
        s0.send_packet(b"dropped").expect("send");
        for _ in 0..5 {
            net.advance_tick();
        }
        assert_eq!(s1.recv_packet(&mut buf).expect("recv"), None);
        assert_eq!(net.stats().packets_dropped, 1);
    }

    #[test]
    fn real_udp_loopback_sockets_exchange_datagrams() {
        let (mut a, mut b) = match UdpPeerSocket::pair_loopback() {
            Ok(pair) => pair,
            Err(e) if e.kind() == ErrorKind::PermissionDenied => return,
            Err(e) => panic!("unexpected bind failure: {e}"),
        };
        assert_eq!(a.remote_addr(), b.local_addr().expect("b local_addr"));
        assert_eq!(b.remote_addr(), a.local_addr().expect("a local_addr"));

        // Oversized datagram must be rejected deterministically without I/O.
        let oversized = [0u8; MAX_PACKET_BYTES + 1];
        assert_eq!(
            a.send_packet(&oversized),
            Err(TransportError::PacketTooLarge)
        );

        // Non-blocking recv on empty socket returns Ok(None).
        let mut buf = [0u8; 64];
        assert_eq!(b.recv_packet(&mut buf).expect("empty recv"), None);

        match a.send_packet(b"exoshell-udp") {
            Ok(sent) => assert_eq!(sent, b"exoshell-udp".len()),
            Err(TransportError::PermissionDenied) => {
                // Restricted OS sandbox blocks UDP sendto even on loopback; bind/recv
                // and error-path invariants above were still verified.
                return;
            }
            Err(other) => panic!("unexpected UDP send error: {other:?}"),
        }

        let mut received = None;
        for _ in 0..100 {
            if let Some(n) = b.recv_packet(&mut buf).expect("recv") {
                received = Some(n);
                break;
            }
            std::thread::yield_now();
        }
        let len = received.expect("loopback datagram must arrive");
        assert_eq!(&buf[..len], b"exoshell-udp");
    }
}
