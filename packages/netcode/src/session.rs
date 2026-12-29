//! GGRS/GGPO-architecture-faithful peer-to-peer rollback session (`P2PSession`).
//!
//! Coordinates non-blocking UDP (or simulated loopback) transport, per-player
//! [`InputQueue`] prediction and misprediction detection, pre-allocated POD
//! [`SnapshotRing`] save/load, redundant sliding-window input transmission,
//! cumulative ACKs, automatic resends, and live FNV-1a desync checksum exchange.
//!
//! Strictly zero floats, zero `HashMap`/`HashSet`, and zero heap allocations in
//! all steady-state tick/poll/rollback paths.

use exoshell_contracts::{FrameSnapshot, InputPacket, MAX_FIGHTERS};
use sim_core::{GameState, step};

use crate::RollbackError;
use crate::input_queue::{DEFAULT_INPUT_QUEUE_CAPACITY, InputQueue};
use crate::protocol::{
    MAX_INPUT_BATCH, MAX_PACKET_BYTES, NetMessage, NetPayload, PacketHeader, decode_message,
    encode_message,
};
use crate::snapshot::SnapshotRing;
use crate::transport::PacketTransport;

/// Default maximum rollback / prediction window in frames (`>= 7` per Phase 1 spec).
pub const DEFAULT_MAX_ROLLBACK_FRAMES: usize = 8;

/// Default pre-allocated snapshot ring capacity in frames.
pub const DEFAULT_SNAPSHOT_CAPACITY: usize = 32;

/// Capacity of the fixed confirmed-checksum ring buffer used for live desync checks.
pub const CHECKSUM_HISTORY_CAPACITY: usize = 128;

/// Capacity of the fixed session event ring buffer.
const EVENT_RING_CAPACITY: usize = 32;

/// Capacity of the fixed per-tick GGRS-style request buffer.
const REQUEST_BUFFER_CAPACITY: usize = 48;

/// Configuration for a [`P2PSession`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct SessionConfig {
    /// Local player slot index (`0` = P1, `1` = P2).
    pub local_player: u8,
    /// Maximum frames the local peer may predict ahead of confirmed remote input.
    /// Must be `>= 1` and `< snapshot_capacity - 1` (Phase 1 target: `>= 7`, default `8`).
    pub max_prediction_window: usize,
    /// Number of [`GameState`] POD slots pre-allocated in [`SnapshotRing`].
    pub snapshot_capacity: usize,
    /// Local input delay in frames (`0..=16`).
    pub input_delay: u64,
    /// Cadence (in confirmed frames) for emitting standalone [`NetPayload::ChecksumReport`]
    /// messages (`1` = every confirmed frame, `0` = piggyback on `Input` packets only).
    pub desync_check_interval: u64,
    /// Ticks between automatic resends of unacknowledged local inputs.
    pub resend_interval_ticks: u32,
    /// Number of `SyncRequest`/`SyncReply` round-trips required before entering
    /// [`SessionState::Running`] (`0` starts running immediately).
    pub sync_packets_required: u8,
    /// Ticks without any incoming datagram before transitioning to
    /// [`SessionState::Disconnected`] (`0` disables timeout).
    pub disconnect_timeout_ticks: u32,
    /// Session identifier embedded in every wire header.
    pub session_id: u32,
}

impl SessionConfig {
    /// Create a default Phase 1 configuration for `local_player` (`0` or `1`).
    pub const fn for_player(local_player: u8) -> Self {
        Self {
            local_player,
            max_prediction_window: DEFAULT_MAX_ROLLBACK_FRAMES,
            snapshot_capacity: DEFAULT_SNAPSHOT_CAPACITY,
            input_delay: 0,
            desync_check_interval: 1,
            resend_interval_ticks: 1,
            sync_packets_required: 3,
            disconnect_timeout_ticks: 300,
            session_id: 1,
        }
    }

    /// Validate configuration invariants.
    pub const fn validate(&self) -> Result<(), RollbackError> {
        if self.local_player as usize >= MAX_FIGHTERS {
            return Err(RollbackError::InvalidConfig("local_player must be 0 or 1"));
        }
        if self.max_prediction_window == 0 {
            return Err(RollbackError::InvalidConfig(
                "max_prediction_window must be >= 1",
            ));
        }
        if self.snapshot_capacity < self.max_prediction_window + 2 {
            return Err(RollbackError::InvalidConfig(
                "snapshot_capacity must be >= max_prediction_window + 2",
            ));
        }
        if self.input_delay > 16 {
            return Err(RollbackError::InvalidConfig(
                "input_delay must be <= 16 frames",
            ));
        }
        if self.max_prediction_window + (self.input_delay as usize) + 4
            >= DEFAULT_INPUT_QUEUE_CAPACITY
        {
            return Err(RollbackError::InvalidConfig(
                "max_prediction_window + input_delay exceeds input queue capacity",
            ));
        }
        Ok(())
    }
}

/// Lifecycle state of a [`P2PSession`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SessionState {
    /// Exchanging `SyncRequest` / `SyncReply` packets with remote peer.
    Synchronizing,
    /// Synchronized and actively stepping / rolling back frames.
    Running,
    /// Peer timed out past `disconnect_timeout_ticks`.
    Disconnected,
}

/// GGRS-style deterministic request trace emitted during [`P2PSession::advance_frame`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SessionRequest {
    /// Save `GameState` POD checkpoint for `frame`.
    SaveGameState {
        /// Frame saved.
        frame: u64,
    },
    /// Restore `GameState` POD checkpoint for `frame` prior to rollback resimulation.
    LoadGameState {
        /// Checkpoint frame restored.
        frame: u64,
    },
    /// Advance simulation to `frame` using `[P1, P2]` inputs.
    AdvanceFrame {
        /// Target frame stepped.
        frame: u64,
        /// Inputs executed for `[P1, P2]`.
        inputs: [InputPacket; MAX_FIGHTERS],
    },
}

/// Asynchronous session events emitted for host/UI telemetry.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SessionEvent {
    /// Initial handshake completed and session entered [`SessionState::Running`].
    Synchronized,
    /// A misprediction triggered rollback from `from_frame` back to `to_frame`.
    Rollback {
        /// Frame the session was on prior to restoring.
        from_frame: u64,
        /// Checkpoint frame restored (`first_incorrect_frame - 1`).
        to_frame: u64,
        /// Number of frames resimulated (`from_frame - to_frame`).
        depth: u64,
    },
    /// Confirmed FNV-1a checksum diverged from remote peer at `frame`.
    DesyncDetected {
        /// Confirmed frame where divergence occurred.
        frame: u64,
        /// Local peer's confirmed FNV-1a checksum.
        local_checksum: u64,
        /// Remote peer's confirmed FNV-1a checksum.
        remote_checksum: u64,
    },
    /// Time-sync hint indicating the local peer is ahead of the remote peer.
    WaitRecommendation {
        /// Suggested frames to pause/skip to equalize frame advantage.
        skip_frames: u8,
    },
    /// Remote peer exceeded `disconnect_timeout_ticks`.
    Disconnected,
}

/// Cumulative runtime telemetry for a [`P2PSession`].
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionStats {
    /// Latest simulation frame currently held by the session.
    pub current_frame: u64,
    /// Highest frame for which both players' inputs are confirmed and resimulated.
    pub confirmed_frame: u64,
    /// Total rollback events executed.
    pub total_rollbacks: u64,
    /// Deepest single rollback observed (in frames resimulated).
    pub max_rollback_depth: u64,
    /// Cumulative number of frames resimulated across all rollbacks.
    pub total_resimulated_frames: u64,
    /// Total frames stepped using predicted remote input.
    pub predicted_frames: u64,
    /// Total UDP datagrams transmitted.
    pub packets_sent: u64,
    /// Total valid UDP datagrams received.
    pub packets_received: u64,
    /// Number of remote confirmed-frame checksums verified identical to local state.
    pub checksum_checks_passed: u64,
    /// Number of confirmed-frame checksum mismatches detected.
    pub desyncs_detected: u64,
    /// Most recent signed local frame advantage (`local_frame - remote_frame`).
    pub local_frame_advantage: i8,
    /// Most recent signed frame advantage reported by the remote peer.
    pub remote_frame_advantage: i8,
}

#[derive(Copy, Clone, Debug, Default)]
struct ChecksumEntry {
    frame: u64,
    checksum: u64,
    valid: bool,
    verified: bool,
}

/// Fixed-capacity ring storing `(frame, checksum)` pairs with zero heap allocation.
#[derive(Clone, Debug)]
pub(crate) struct ChecksumRing<const CAP: usize = CHECKSUM_HISTORY_CAPACITY> {
    entries: [ChecksumEntry; CAP],
}

impl<const CAP: usize> ChecksumRing<CAP> {
    pub(crate) const fn new() -> Self {
        Self {
            entries: [ChecksumEntry {
                frame: 0,
                checksum: 0,
                valid: false,
                verified: false,
            }; CAP],
        }
    }

    #[inline]
    pub(crate) fn insert(&mut self, frame: u64, checksum: u64) {
        if frame == 0 {
            return;
        }
        let idx = (frame as usize) % CAP;
        let existing = self.entries[idx];
        if existing.valid && existing.frame == frame && existing.checksum == checksum {
            return;
        }
        self.entries[idx] = ChecksumEntry {
            frame,
            checksum,
            valid: true,
            verified: false,
        };
    }

    #[inline]
    pub(crate) fn get(&self, frame: u64) -> Option<u64> {
        if frame == 0 {
            return None;
        }
        let idx = (frame as usize) % CAP;
        let entry = self.entries[idx];
        if entry.valid && entry.frame == frame {
            Some(entry.checksum)
        } else {
            None
        }
    }
}

struct EventRing<const CAP: usize = EVENT_RING_CAPACITY> {
    buf: [Option<SessionEvent>; CAP],
    head: usize,
    len: usize,
}

impl<const CAP: usize> EventRing<CAP> {
    const fn new() -> Self {
        Self {
            buf: [None; CAP],
            head: 0,
            len: 0,
        }
    }

    fn push(&mut self, ev: SessionEvent) {
        if self.len == CAP {
            // Overwrite oldest unread event without allocating.
            self.buf[self.head] = Some(ev);
            self.head = (self.head + 1) % CAP;
        } else {
            let tail = (self.head + self.len) % CAP;
            self.buf[tail] = Some(ev);
            self.len += 1;
        }
    }

    fn pop(&mut self) -> Option<SessionEvent> {
        if self.len == 0 {
            return None;
        }
        let ev = self.buf[self.head].take();
        self.head = (self.head + 1) % CAP;
        self.len -= 1;
        ev
    }
}

/// GGRS/GGPO-faithful peer-to-peer rollback session driving `sim-core`'s [`GameState`] POD.
pub struct P2PSession<T: PacketTransport> {
    config: SessionConfig,
    transport: T,
    session_state: SessionState,
    state: GameState,
    snapshots: SnapshotRing,
    local_queue: InputQueue<DEFAULT_INPUT_QUEUE_CAPACITY>,
    remote_queue: InputQueue<DEFAULT_INPUT_QUEUE_CAPACITY>,
    local_confirmed_checksums: ChecksumRing<CHECKSUM_HISTORY_CAPACITY>,
    remote_checksums: ChecksumRing<CHECKSUM_HISTORY_CAPACITY>,
    confirmed_frame: u64,
    remote_ack_frame: u64,
    remote_peer_frame: u64,
    tx_sequence: u32,
    sync_roundtrips_remaining: u8,
    sync_token: u32,
    ticks_since_last_recv: u32,
    ticks_since_last_send: u32,
    ticks_since_quality_report: u32,
    last_sent_checksum_frame: u64,
    events: EventRing<EVENT_RING_CAPACITY>,
    last_requests: [Option<SessionRequest>; REQUEST_BUFFER_CAPACITY],
    last_request_count: usize,
    stats: SessionStats,
    first_desync: Option<(u64, u64, u64)>,
    tx_buf: [u8; MAX_PACKET_BYTES],
    rx_buf: [u8; MAX_PACKET_BYTES],
}

impl<T: PacketTransport> P2PSession<T> {
    /// Initialize a new peer-to-peer rollback session.
    ///
    /// Pre-allocates the [`SnapshotRing`] slab once during construction; all
    /// subsequent steady-state calls (`poll_remote_clients`, `add_local_input`,
    /// `advance_frame`, rollback save/load/resimulate) perform zero heap allocations.
    pub fn new(
        initial_state: GameState,
        config: SessionConfig,
        transport: T,
    ) -> Result<Self, RollbackError> {
        config.validate()?;

        let remote_player = 1 - config.local_player;
        let snapshots = SnapshotRing::new(config.snapshot_capacity, initial_state);
        let initial_session_state = if config.sync_packets_required == 0 {
            SessionState::Running
        } else {
            SessionState::Synchronizing
        };

        let mut session = Self {
            config,
            transport,
            session_state: initial_session_state,
            state: initial_state,
            snapshots,
            local_queue: InputQueue::new(config.local_player, config.input_delay),
            remote_queue: InputQueue::new(remote_player, 0),
            local_confirmed_checksums: ChecksumRing::new(),
            remote_checksums: ChecksumRing::new(),
            confirmed_frame: initial_state.frame_number,
            remote_ack_frame: 0,
            remote_peer_frame: 0,
            tx_sequence: 0,
            sync_roundtrips_remaining: config.sync_packets_required,
            sync_token: 0xA5A5_0000 | u32::from(config.local_player),
            ticks_since_last_recv: 0,
            ticks_since_last_send: 0,
            ticks_since_quality_report: 0,
            last_sent_checksum_frame: 0,
            events: EventRing::new(),
            last_requests: [None; REQUEST_BUFFER_CAPACITY],
            last_request_count: 0,
            stats: SessionStats {
                current_frame: initial_state.frame_number,
                confirmed_frame: initial_state.frame_number,
                ..SessionStats::default()
            },
            first_desync: None,
            tx_buf: [0u8; MAX_PACKET_BYTES],
            rx_buf: [0u8; MAX_PACKET_BYTES],
        };

        if initial_session_state == SessionState::Running {
            session.events.push(SessionEvent::Synchronized);
        }

        Ok(session)
    }

    /// Borrow the active simulation [`GameState`].
    #[inline]
    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// Current session lifecycle state (`Synchronizing`, `Running`, or `Disconnected`).
    #[inline]
    pub fn session_state(&self) -> SessionState {
        self.session_state
    }

    /// Active [`SessionConfig`].
    #[inline]
    pub fn config(&self) -> SessionConfig {
        self.config
    }

    /// Snapshot of cumulative rollback, packet, and checksum telemetry.
    #[inline]
    pub fn stats(&self) -> SessionStats {
        self.stats
    }

    /// Highest simulation frame confirmed for both players and free of pending rollbacks.
    #[inline]
    pub fn confirmed_frame(&self) -> u64 {
        self.confirmed_frame
    }

    /// Look up the local peer's confirmed FNV-1a checksum for `frame`, if retained.
    #[inline]
    pub fn confirmed_checksum(&self, frame: u64) -> Option<u64> {
        self.local_confirmed_checksums.get(frame)
    }

    /// Borrow the retained [`GameState`] checkpoint at `frame`, if still in the snapshot ring.
    #[inline]
    pub fn snapshot_at(&self, frame: u64) -> Option<&GameState> {
        self.snapshots.load(frame)
    }

    /// Return the first confirmed desync detected against the remote peer, if any.
    #[inline]
    pub fn desync(&self) -> Option<RollbackError> {
        self.first_desync
            .map(|(frame, local, remote)| RollbackError::DesyncDetected {
                frame,
                expected_checksum: local,
                actual_checksum: remote,
            })
    }

    /// Pop the next unread [`SessionEvent`].
    #[inline]
    pub fn pop_event(&mut self) -> Option<SessionEvent> {
        self.events.pop()
    }

    /// Slice of GGRS-style [`SessionRequest`] items executed during the most recent
    /// [`Self::advance_frame`] or [`Self::process_pending_rollback`] call.
    #[inline]
    pub fn last_requests(&self) -> &[Option<SessionRequest>] {
        &self.last_requests[..self.last_request_count]
    }

    /// Signed frame difference between this peer and the remote peer (`local - remote`).
    #[inline]
    pub fn frames_ahead(&self) -> i32 {
        let diff = (self.state.frame_number as i128) - (self.remote_peer_frame as i128);
        diff.clamp(i128::from(i32::MIN), i128::from(i32::MAX)) as i32
    }

    /// Borrow the underlying [`PacketTransport`].
    #[inline]
    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Mutably borrow the underlying [`PacketTransport`].
    #[inline]
    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Intentionally mutate a field of the live [`GameState`] and recompute its checksum.
    ///
    /// Intended strictly for automated desync-detection verification tests.
    pub fn corrupt_state_for_desync_test(&mut self) {
        self.state.fighters[0].hp = self.state.fighters[0].hp.saturating_sub(1);
        self.state.checksum = self.state.compute_checksum();
        self.snapshots.save(&self.state);
    }

    /// Drain all incoming datagrams from the transport, update remote inputs/ACKs/checksums,
    /// drive the sync handshake, and trigger periodic resends of unacknowledged inputs.
    ///
    /// Returns the number of valid datagrams processed. Performs zero heap allocations.
    pub fn poll_remote_clients(&mut self) -> Result<usize, RollbackError> {
        if self.session_state == SessionState::Disconnected {
            return Err(RollbackError::Disconnected);
        }

        let mut received_count = 0usize;
        let mut need_input_ack = false;

        loop {
            let maybe_len = self
                .transport
                .recv_packet(&mut self.rx_buf)
                .map_err(RollbackError::Transport)?;
            let Some(len) = maybe_len else {
                break;
            };

            let msg = match decode_message(&self.rx_buf[..len]) {
                Ok(m) => m,
                Err(_) => continue, // Drop corrupted/stray UDP datagrams cleanly.
            };
            if msg.header.session_id != self.config.session_id {
                continue;
            }

            received_count += 1;
            self.stats.packets_received = self.stats.packets_received.saturating_add(1);
            self.ticks_since_last_recv = 0;

            match msg.payload {
                NetPayload::SyncRequest { random_request } => {
                    self.send_payload(NetPayload::SyncReply {
                        random_reply: random_request,
                    })?;
                }
                NetPayload::SyncReply { random_reply } => {
                    if self.session_state == SessionState::Synchronizing
                        && random_reply == self.sync_token
                    {
                        self.sync_roundtrips_remaining =
                            self.sync_roundtrips_remaining.saturating_sub(1);
                        self.sync_token = self.sync_token.wrapping_add(1);
                        if self.sync_roundtrips_remaining == 0 {
                            self.session_state = SessionState::Running;
                            self.events.push(SessionEvent::Synchronized);
                        }
                    }
                }
                NetPayload::Input {
                    peer_frame,
                    ack_frame,
                    start_frame,
                    count,
                    buttons,
                    checksum_frame,
                    checksum,
                } => {
                    if self.session_state == SessionState::Synchronizing {
                        self.session_state = SessionState::Running;
                        self.events.push(SessionEvent::Synchronized);
                    }
                    if peer_frame > self.remote_peer_frame {
                        self.remote_peer_frame = peer_frame;
                    }
                    if ack_frame > self.remote_ack_frame {
                        self.remote_ack_frame = ack_frame;
                    }

                    let mut any_new = false;
                    for (offset, &btn) in buttons.iter().take(count as usize).enumerate() {
                        let f = start_frame.saturating_add(offset as u64);
                        if self.remote_queue.add_confirmed_input(f, btn) {
                            any_new = true;
                        }
                    }
                    if any_new {
                        need_input_ack = true;
                    }

                    if checksum_frame > 0 {
                        self.remote_checksums.insert(checksum_frame, checksum);
                    }
                }
                NetPayload::InputAck {
                    ack_frame,
                    peer_frame,
                } => {
                    if ack_frame > self.remote_ack_frame {
                        self.remote_ack_frame = ack_frame;
                    }
                    if peer_frame > self.remote_peer_frame {
                        self.remote_peer_frame = peer_frame;
                    }
                }
                NetPayload::ChecksumReport { frame, checksum } => {
                    if frame > 0 {
                        self.remote_checksums.insert(frame, checksum);
                    }
                }
                NetPayload::QualityReport {
                    frame_advantage,
                    ping_token,
                } => {
                    self.stats.remote_frame_advantage = frame_advantage;
                    self.send_payload(NetPayload::QualityReply { ping_token })?;
                }
                NetPayload::QualityReply { .. } | NetPayload::KeepAlive => {}
            }
        }

        if received_count == 0 {
            self.ticks_since_last_recv = self.ticks_since_last_recv.saturating_add(1);
            if self.config.disconnect_timeout_ticks > 0
                && self.ticks_since_last_recv >= self.config.disconnect_timeout_ticks
            {
                self.session_state = SessionState::Disconnected;
                self.events.push(SessionEvent::Disconnected);
                return Err(RollbackError::Disconnected);
            }
        }

        self.ticks_since_last_send = self.ticks_since_last_send.saturating_add(1);
        self.ticks_since_quality_report = self.ticks_since_quality_report.saturating_add(1);

        match self.session_state {
            SessionState::Synchronizing => {
                self.send_payload(NetPayload::SyncRequest {
                    random_request: self.sync_token,
                })?;
            }
            SessionState::Running => {
                let has_unacked_local =
                    self.local_queue.last_confirmed_frame() > self.remote_ack_frame;
                if has_unacked_local
                    && self.ticks_since_last_send >= self.config.resend_interval_ticks.max(1)
                {
                    self.resend_unacked_inputs()?;
                } else if need_input_ack {
                    self.send_payload(NetPayload::InputAck {
                        ack_frame: self.remote_queue.last_confirmed_frame(),
                        peer_frame: self.state.frame_number,
                    })?;
                }
                if self.ticks_since_quality_report >= 16 {
                    self.ticks_since_quality_report = 0;
                    self.send_payload(NetPayload::QualityReport {
                        frame_advantage: self.stats.local_frame_advantage,
                        ping_token: self.tx_sequence,
                    })?;
                }
            }
            SessionState::Disconnected => {}
        }

        self.update_frame_advantage();
        Ok(received_count)
    }

    /// Record the local player's button bitmask for the upcoming frame (applying
    /// SOCD cleaning and configured `input_delay`) and transmit a redundant sliding
    /// window `Input` datagram to the remote peer.
    ///
    /// Returns the target frame index the input was scheduled for.
    pub fn add_local_input(&mut self, buttons: u16) -> Result<u64, RollbackError> {
        if self.session_state == SessionState::Disconnected {
            return Err(RollbackError::Disconnected);
        }
        if self.session_state != SessionState::Running {
            return Err(RollbackError::NotSynchronized);
        }

        let target_frame = self
            .local_queue
            .add_local_input(self.state.frame_number, buttons);
        self.send_input_window()?;
        Ok(target_frame)
    }

    /// Retransmit all unacknowledged local inputs (up to [`MAX_INPUT_BATCH`] frames)
    /// along with the latest cumulative ACK and confirmed FNV-1a checksum.
    pub fn resend_unacked_inputs(&mut self) -> Result<(), RollbackError> {
        if self.session_state == SessionState::Disconnected {
            return Err(RollbackError::Disconnected);
        }
        self.send_input_window()
    }

    /// Execute any pending rollback triggered by newly received remote inputs,
    /// advance the confirmed frontier, and verify remote FNV-1a checksums.
    ///
    /// Returns `Ok(Some(depth))` if a rollback of `depth` frames occurred, or
    /// `Ok(None)` if no misprediction was pending.
    pub fn process_pending_rollback(&mut self) -> Result<Option<u64>, RollbackError> {
        let current_frame = self.state.frame_number;
        let mut rolled_back_depth = None;

        if let Some(incorrect_frame) = self.remote_queue.first_incorrect_frame() {
            if incorrect_frame <= current_frame {
                let restore_frame = incorrect_frame.saturating_sub(1);
                let saved_state = self.snapshots.load_copy(restore_frame).ok_or(
                    RollbackError::CheckpointMissing {
                        target_frame: restore_frame,
                    },
                )?;

                self.state = saved_state;
                self.push_request(SessionRequest::LoadGameState {
                    frame: restore_frame,
                });
                self.remote_queue.reset_prediction(incorrect_frame);

                for f in incorrect_frame..=current_frame {
                    let inputs = self.gather_frame_inputs(f)?;
                    let _ = step(&mut self.state, inputs);
                    self.snapshots.save(&self.state);
                    self.push_request(SessionRequest::AdvanceFrame { frame: f, inputs });
                    self.push_request(SessionRequest::SaveGameState { frame: f });
                }

                let depth = current_frame.saturating_sub(restore_frame);
                self.stats.total_rollbacks = self.stats.total_rollbacks.saturating_add(1);
                self.stats.total_resimulated_frames =
                    self.stats.total_resimulated_frames.saturating_add(depth);
                if depth > self.stats.max_rollback_depth {
                    self.stats.max_rollback_depth = depth;
                }
                self.events.push(SessionEvent::Rollback {
                    from_frame: current_frame,
                    to_frame: restore_frame,
                    depth,
                });
                rolled_back_depth = Some(depth);
            } else {
                // Incorrect frame is beyond current simulation frontier; clear marker.
                self.remote_queue.reset_prediction(incorrect_frame);
            }
        }

        self.advance_confirmed_frontier()?;
        Ok(rolled_back_depth)
    }

    /// Resolve any pending rollback, step the simulation forward by one 60 FPS frame,
    /// save the resulting [`GameState`] POD snapshot, and verify confirmed checksums.
    ///
    /// Performs zero heap allocations.
    pub fn advance_frame(&mut self) -> Result<FrameSnapshot, RollbackError> {
        if self.session_state == SessionState::Disconnected {
            return Err(RollbackError::Disconnected);
        }
        if self.session_state != SessionState::Running {
            return Err(RollbackError::NotSynchronized);
        }

        self.last_request_count = 0;

        // 1. Resolve any misprediction discovered by newly received remote packets.
        self.process_pending_rollback()?;

        let next_frame = self.state.frame_number.saturating_add(1);

        // 2. Enforce configurable maximum prediction / rollback window.
        let predicted_ahead = next_frame.saturating_sub(self.remote_queue.last_confirmed_frame());
        if predicted_ahead > self.config.max_prediction_window as u64 {
            // Proactively resend unacked inputs so the remote peer can advance.
            let _ = self.send_input_window();
            return Err(RollbackError::PredictionThresholdReached {
                current_frame: self.state.frame_number,
                confirmed_frame: self.confirmed_frame,
                max_prediction_window: self.config.max_prediction_window,
            });
        }

        // 3. Ensure local input for `next_frame` has been queued.
        if self.local_queue.confirmed_buttons_at(next_frame).is_none() {
            return Err(RollbackError::LocalInputMissing { frame: next_frame });
        }

        // 4. Gather local (confirmed) + remote (confirmed or predicted) inputs and step sim.
        let (inputs, remote_confirmed) = self.gather_frame_inputs_with_status(next_frame)?;
        if !remote_confirmed {
            self.stats.predicted_frames = self.stats.predicted_frames.saturating_add(1);
        }

        let snap = step(&mut self.state, inputs);
        self.snapshots.save(&self.state);
        self.push_request(SessionRequest::AdvanceFrame {
            frame: next_frame,
            inputs,
        });
        self.push_request(SessionRequest::SaveGameState { frame: next_frame });

        self.stats.current_frame = self.state.frame_number;
        self.advance_confirmed_frontier()?;
        self.update_frame_advantage();

        Ok(snap)
    }

    /// Drain any pending rollback, update confirmed checksums, and emit a final
    /// `ChecksumReport` for the highest confirmed frame if not yet sent.
    pub fn finalize_and_verify(&mut self) -> Result<(), RollbackError> {
        self.last_request_count = 0;
        self.process_pending_rollback()?;
        if self.confirmed_frame > self.last_sent_checksum_frame
            && let Some(cs) = self.local_confirmed_checksums.get(self.confirmed_frame)
        {
            self.send_payload(NetPayload::ChecksumReport {
                frame: self.confirmed_frame,
                checksum: cs,
            })?;
            self.last_sent_checksum_frame = self.confirmed_frame;
        }
        Ok(())
    }

    fn gather_frame_inputs(
        &mut self,
        frame: u64,
    ) -> Result<[InputPacket; MAX_FIGHTERS], RollbackError> {
        let (inputs, _) = self.gather_frame_inputs_with_status(frame)?;
        Ok(inputs)
    }

    fn gather_frame_inputs_with_status(
        &mut self,
        frame: u64,
    ) -> Result<([InputPacket; MAX_FIGHTERS], bool), RollbackError> {
        let local_buttons = self
            .local_queue
            .confirmed_buttons_at(frame)
            .ok_or(RollbackError::LocalInputMissing { frame })?;
        let local_pkt = InputPacket::new(frame, self.config.local_player, local_buttons);
        let (remote_pkt, remote_confirmed) = self.remote_queue.get_input_for_frame(frame);

        let inputs = if self.config.local_player == 0 {
            [local_pkt, remote_pkt]
        } else {
            [remote_pkt, local_pkt]
        };
        Ok((inputs, remote_confirmed))
    }

    fn advance_confirmed_frontier(&mut self) -> Result<(), RollbackError> {
        // Never confirm frames while a rollback at or before `current_frame` is pending.
        if let Some(incorrect) = self.remote_queue.first_incorrect_frame()
            && incorrect <= self.state.frame_number
        {
            return Ok(());
        }

        let target_confirmed = self
            .state
            .frame_number
            .min(self.local_queue.last_confirmed_frame())
            .min(self.remote_queue.last_confirmed_frame());

        if target_confirmed > self.confirmed_frame {
            for f in (self.confirmed_frame + 1)..=target_confirmed {
                if let Some(checksum) = self.snapshots.checksum_at(f) {
                    self.local_confirmed_checksums.insert(f, checksum);
                    if self.config.desync_check_interval > 0
                        && f % self.config.desync_check_interval == 0
                        && f > self.last_sent_checksum_frame
                    {
                        self.send_payload(NetPayload::ChecksumReport { frame: f, checksum })?;
                        self.last_sent_checksum_frame = f;
                    }
                }
            }
            self.confirmed_frame = target_confirmed;
            self.stats.confirmed_frame = target_confirmed;
        }

        self.verify_remote_checksums();
        Ok(())
    }

    fn verify_remote_checksums(&mut self) {
        let confirmed = self.confirmed_frame;
        for entry in &mut self.remote_checksums.entries {
            if !entry.valid || entry.verified || entry.frame > confirmed {
                continue;
            }
            if let Some(local_cs) = self.local_confirmed_checksums.get(entry.frame) {
                entry.verified = true;
                if local_cs != entry.checksum {
                    self.stats.desyncs_detected = self.stats.desyncs_detected.saturating_add(1);
                    if self.first_desync.is_none() {
                        self.first_desync = Some((entry.frame, local_cs, entry.checksum));
                    }
                    self.events.push(SessionEvent::DesyncDetected {
                        frame: entry.frame,
                        local_checksum: local_cs,
                        remote_checksum: entry.checksum,
                    });
                } else {
                    self.stats.checksum_checks_passed =
                        self.stats.checksum_checks_passed.saturating_add(1);
                }
            } else {
                // Frame fell out of our confirmed history ring; mark retired.
                entry.verified = true;
            }
        }
    }

    fn send_input_window(&mut self) -> Result<(), RollbackError> {
        let latest_local = self.local_queue.last_confirmed_frame();
        let mut buttons = [0u16; MAX_INPUT_BATCH];
        let mut start_frame = 0u64;
        let mut count = 0u8;

        if latest_local > 0 {
            let earliest_needed = self.remote_ack_frame.saturating_add(1);
            let window_floor = latest_local
                .saturating_add(1)
                .saturating_sub(MAX_INPUT_BATCH as u64)
                .max(1);
            let mut from = earliest_needed.max(window_floor).min(latest_local);

            // Ensure `from` is still retained in the local input ring.
            while from < latest_local && self.local_queue.confirmed_buttons_at(from).is_none() {
                from += 1;
            }
            start_frame = from;

            let mut f = from;
            while f <= latest_local && (count as usize) < MAX_INPUT_BATCH {
                if let Some(b) = self.local_queue.confirmed_buttons_at(f) {
                    buttons[count as usize] = b;
                    count += 1;
                } else {
                    break;
                }
                f += 1;
            }
        }

        let (checksum_frame, checksum) = if self.confirmed_frame > 0 {
            match self.local_confirmed_checksums.get(self.confirmed_frame) {
                Some(cs) => (self.confirmed_frame, cs),
                None => (0, 0),
            }
        } else {
            (0, 0)
        };

        self.send_payload(NetPayload::Input {
            peer_frame: self.state.frame_number,
            ack_frame: self.remote_queue.last_confirmed_frame(),
            start_frame,
            count,
            buttons,
            checksum_frame,
            checksum,
        })
    }

    fn send_payload(&mut self, payload: NetPayload) -> Result<(), RollbackError> {
        self.tx_sequence = self.tx_sequence.wrapping_add(1);
        let msg = NetMessage {
            header: PacketHeader {
                session_id: self.config.session_id,
                sequence: self.tx_sequence,
            },
            payload,
        };
        let len = encode_message(&msg, &mut self.tx_buf).map_err(RollbackError::Protocol)?;
        self.transport
            .send_packet(&self.tx_buf[..len])
            .map_err(RollbackError::Transport)?;
        self.stats.packets_sent = self.stats.packets_sent.saturating_add(1);
        self.ticks_since_last_send = 0;
        Ok(())
    }

    fn push_request(&mut self, req: SessionRequest) {
        if self.last_request_count < REQUEST_BUFFER_CAPACITY {
            self.last_requests[self.last_request_count] = Some(req);
            self.last_request_count += 1;
        }
    }

    fn update_frame_advantage(&mut self) {
        let diff = (self.state.frame_number as i128) - (self.remote_peer_frame as i128);
        self.stats.local_frame_advantage =
            diff.clamp(i128::from(i8::MIN), i128::from(i8::MAX)) as i8;
        if self.stats.local_frame_advantage >= 3 {
            let skip = (self.stats.local_frame_advantage / 2).clamp(1, 2) as u8;
            self.events
                .push(SessionEvent::WaitRecommendation { skip_frames: skip });
        }
    }
}
