//! Deterministic forced rollback sync-test harnesses and two-peer P2P rollback
//! verification suites (both simulated fault-injected loopback and real OS UDP loopback).

use exoshell_contracts::{FrameSnapshot, InputPacket, MAX_FIGHTERS, input_bits};
use sim_core::{GameState, step};

use crate::RollbackError;
use crate::session::{ChecksumRing, P2PSession, SessionConfig, SessionState};
use crate::snapshot::SnapshotRing;
use crate::transport::{SimulatedLinkConfig, SimulatedNetwork, SimulatedSocket, UdpPeerSocket};

/// Summary report returned by forced-rollback and P2P sync-test harnesses.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncTestReport {
    /// Total simulation frames verified.
    pub frames_simulated: u64,
    /// Total rollback events executed across peer(s).
    pub total_rollbacks: u64,
    /// Maximum rollback depth observed (in frames resimulated).
    pub max_rollback_depth: u64,
    /// Cumulative number of frames resimulated across all rollbacks.
    pub total_resimulated_frames: u64,
    /// Total state checksum desyncs observed (must be `0` to pass).
    pub desync_count: u64,
    /// Total frame-by-frame / peer-to-peer FNV-1a checksum verifications passed.
    pub checksum_verifications: u64,
    /// Datagrams transmitted by Peer 0 (`0` for single-session forced rollback).
    pub p1_packets_sent: u64,
    /// Datagrams transmitted by Peer 1 (`0` for single-session forced rollback).
    pub p2_packets_sent: u64,
    /// Final authoritative FNV-1a `u64` state checksum at `frames_simulated`.
    pub final_checksum: u64,
}

/// Configuration for two-peer [`P2PSyncTestHarness`] and [`run_p2p_rollback_sync_test`].
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct P2PSyncTestConfig {
    /// Maximum rollback / prediction window (must be `>= 7` for Phase 1 gate).
    pub max_prediction_window: usize,
    /// Local input delay in frames (`0..=16`).
    pub input_delay: u64,
    /// Cadence for standalone `ChecksumReport` messages.
    pub desync_check_interval: u64,
    /// Directional fault-injection link profile.
    pub link_config: SimulatedLinkConfig,
}

impl Default for P2PSyncTestConfig {
    fn default() -> Self {
        Self::preset_forced_7_frame_rollback()
    }
}

impl P2PSyncTestConfig {
    /// Deterministic link profile calibrated to repeatedly trigger deep **7-frame**
    /// rollbacks (via periodic 6-tick burst blackouts + 1-tick base delay) alongside
    /// jitter and mild packet loss across long 10,000-frame runs.
    pub const fn preset_forced_7_frame_rollback() -> Self {
        Self {
            max_prediction_window: 8,
            input_delay: 0,
            desync_check_interval: 1,
            link_config: SimulatedLinkConfig {
                base_delay_ticks: 1,
                jitter_ticks: 1,
                drop_rate_bps: 300,
                duplicate_rate_bps: 200,
                reorder_rate_bps: 200,
                burst_drop_every_n_ticks: 40,
                burst_drop_length_ticks: 6,
                seed: 0x0707_1000_2026_0001,
            },
        }
    }

    /// Jittery real-world-style WAN link profile (2-tick base delay, 3-tick jitter,
    /// 8% packet loss, 6% out-of-order delivery, 4% duplicate packets).
    pub const fn preset_jittery_network() -> Self {
        Self {
            max_prediction_window: 8,
            input_delay: 1,
            desync_check_interval: 4,
            link_config: SimulatedLinkConfig {
                base_delay_ticks: 2,
                jitter_ticks: 3,
                drop_rate_bps: 800,
                duplicate_rate_bps: 400,
                reorder_rate_bps: 600,
                burst_drop_every_n_ticks: 0,
                burst_drop_length_ticks: 0,
                seed: 0x0A1B_2C3D_4E5F_6789,
            },
        }
    }
}

/// Pre-allocated forced-rollback verification harness for zero-allocation steady-state loops.
///
/// Allocates its checkpoint slab **once** in [`ForcedRollbackHarness::new`]; calling
/// [`ForcedRollbackHarness::step_frame`] performs strictly zero heap allocations.
pub struct ForcedRollbackHarness {
    baseline: GameState,
    replayed: GameState,
    snapshots: SnapshotRing,
    input_history: Box<[(u64, [InputPacket; MAX_FIGHTERS])]>,
    rollback_depth: u64,
    report: SyncTestReport,
}

impl ForcedRollbackHarness {
    /// Construct a forced-rollback harness for any initial [`GameState`] and `rollback_depth`.
    pub fn new(initial_state: GameState, rollback_depth: u64) -> Result<Self, RollbackError> {
        if rollback_depth == 0 {
            return Err(RollbackError::InvalidConfig("rollback_depth must be >= 1"));
        }
        let ring_cap = (rollback_depth as usize).saturating_add(4).max(16);
        let snapshots = SnapshotRing::new(ring_cap, initial_state);
        let empty_entry = (0u64, [InputPacket::new(0, 0, 0), InputPacket::new(0, 1, 0)]);
        let mut hist = Vec::with_capacity(ring_cap);
        for _ in 0..ring_cap {
            hist.push(empty_entry);
        }

        Ok(Self {
            baseline: initial_state,
            replayed: initial_state,
            snapshots,
            input_history: hist.into_boxed_slice(),
            rollback_depth,
            report: SyncTestReport {
                final_checksum: initial_state.checksum,
                ..SyncTestReport::default()
            },
        })
    }

    /// Step one frame on both baseline and rollback state, forcing a full
    /// `rollback_depth`-frame restore & fast-forward on every eligible frame and
    /// asserting exact FNV-1a checksum parity.
    ///
    /// Performs strictly zero heap allocations.
    pub fn step_frame(
        &mut self,
        inputs: [InputPacket; MAX_FIGHTERS],
    ) -> Result<FrameSnapshot, RollbackError> {
        let baseline_snap = step(&mut self.baseline, inputs);
        let forward_snap = step(&mut self.replayed, inputs);
        let frame = forward_snap.frame_number;

        let slot = (frame as usize) % self.input_history.len();
        self.input_history[slot] = (frame, inputs);
        self.snapshots.save(&self.replayed);

        if forward_snap.checksum != baseline_snap.checksum {
            self.report.desync_count = self.report.desync_count.saturating_add(1);
            return Err(RollbackError::DesyncDetected {
                frame,
                expected_checksum: baseline_snap.checksum,
                actual_checksum: forward_snap.checksum,
            });
        }
        self.report.checksum_verifications = self.report.checksum_verifications.saturating_add(1);

        if frame > self.rollback_depth {
            let restore_target = frame - self.rollback_depth;
            let saved = self.snapshots.load_copy(restore_target).ok_or(
                RollbackError::CheckpointMissing {
                    target_frame: restore_target,
                },
            )?;

            self.replayed = saved;
            let mut last_snap = self.replayed.to_snapshot();
            for f in (restore_target + 1)..=frame {
                let hist_slot = (f as usize) % self.input_history.len();
                let (hist_frame, hist_inputs) = self.input_history[hist_slot];
                let step_inputs = if hist_frame == f {
                    hist_inputs
                } else {
                    [InputPacket::new(f, 0, 0), InputPacket::new(f, 1, 0)]
                };
                last_snap = step(&mut self.replayed, step_inputs);
                self.snapshots.save(&self.replayed);
            }

            self.report.total_rollbacks = self.report.total_rollbacks.saturating_add(1);
            self.report.total_resimulated_frames = self
                .report
                .total_resimulated_frames
                .saturating_add(self.rollback_depth);
            if self.rollback_depth > self.report.max_rollback_depth {
                self.report.max_rollback_depth = self.rollback_depth;
            }

            if last_snap.checksum != baseline_snap.checksum {
                self.report.desync_count = self.report.desync_count.saturating_add(1);
                return Err(RollbackError::DesyncDetected {
                    frame,
                    expected_checksum: baseline_snap.checksum,
                    actual_checksum: last_snap.checksum,
                });
            }
            self.report.checksum_verifications =
                self.report.checksum_verifications.saturating_add(1);
        }

        self.report.frames_simulated = self.report.frames_simulated.saturating_add(1);
        self.report.final_checksum = baseline_snap.checksum;
        Ok(baseline_snap)
    }

    /// Borrow the clean forward reference [`GameState`].
    #[inline]
    pub fn baseline_state(&self) -> &GameState {
        &self.baseline
    }

    /// Borrow the rolled-back [`GameState`].
    #[inline]
    pub fn replayed_state(&self) -> &GameState {
        &self.replayed
    }

    /// Snapshot of cumulative verification metrics.
    #[inline]
    pub fn report(&self) -> SyncTestReport {
        self.report
    }
}

/// Pre-allocated two-peer P2P rollback harness comparing Peer 0, Peer 1, and a clean
/// forward reference over a fault-injected [`SimulatedNetwork`].
///
/// Allocates all slabs once in [`P2PSyncTestHarness::new`]; calling
/// [`P2PSyncTestHarness::run_frames`] performs strictly zero heap allocations.
pub struct P2PSyncTestHarness {
    baseline: GameState,
    peer0: P2PSession<SimulatedSocket>,
    peer1: P2PSession<SimulatedSocket>,
    net: SimulatedNetwork,
    reference_checksums: ChecksumRing<256>,
    input_delay: u64,
    verified_p0_up_to: u64,
    verified_p1_up_to: u64,
    reference_frame_verifications: u64,
}

impl P2PSyncTestHarness {
    /// Construct a synchronized two-peer harness from any initial [`GameState`].
    pub fn new(initial_state: GameState, config: P2PSyncTestConfig) -> Result<Self, RollbackError> {
        let (net, sock0, sock1) = SimulatedNetwork::new(config.link_config);
        let snap_cap = config.max_prediction_window.saturating_add(16).max(32);

        let mut cfg0 = SessionConfig::for_player(0);
        cfg0.max_prediction_window = config.max_prediction_window;
        cfg0.snapshot_capacity = snap_cap;
        cfg0.input_delay = config.input_delay;
        cfg0.desync_check_interval = config.desync_check_interval;
        cfg0.sync_packets_required = 3;
        cfg0.disconnect_timeout_ticks = 0;

        let mut cfg1 = cfg0;
        cfg1.local_player = 1;

        let peer0 = P2PSession::new(initial_state, cfg0, sock0)?;
        let peer1 = P2PSession::new(initial_state, cfg1, sock1)?;

        Ok(Self {
            baseline: initial_state,
            peer0,
            peer1,
            net,
            reference_checksums: ChecksumRing::new(),
            input_delay: config.input_delay,
            verified_p0_up_to: initial_state.frame_number,
            verified_p1_up_to: initial_state.frame_number,
            reference_frame_verifications: 0,
        })
    }

    /// Execute the initial `SyncRequest` / `SyncReply` handshake until both peers
    /// enter [`SessionState::Running`].
    pub fn synchronize(&mut self) -> Result<(), RollbackError> {
        for _ in 0..1_000 {
            self.peer0.poll_remote_clients()?;
            self.peer1.poll_remote_clients()?;
            if self.peer0.session_state() == SessionState::Running
                && self.peer1.session_state() == SessionState::Running
            {
                return Ok(());
            }
            self.net.advance_tick();
        }
        Err(RollbackError::NotSynchronized)
    }

    /// Run `total_frames` across Reference, Peer 0, and Peer 1 using `input_fn`,
    /// asserting exact frame-by-frame FNV-1a checksum parity for every frame `1..=total_frames`.
    ///
    /// Performs strictly zero heap allocations.
    pub fn run_frames<F>(
        &mut self,
        total_frames: u64,
        mut input_fn: F,
    ) -> Result<SyncTestReport, RollbackError>
    where
        F: FnMut(u64) -> [InputPacket; MAX_FIGHTERS],
    {
        if self.peer0.session_state() != SessionState::Running
            || self.peer1.session_state() != SessionState::Running
        {
            self.synchronize()?;
        }

        let start_frame = self.baseline.frame_number;
        let target_end_frame = start_frame.saturating_add(total_frames);
        let max_ticks = total_frames.saturating_mul(20).saturating_add(2_000);

        // Pre-compute delayed reference schedule:
        // Local inputs added at session frame F apply to `target = F + 1 + input_delay`.
        // Frames `start_frame + 1 ..= start_frame + input_delay` execute neutral `0`.
        let mut ticks = 0u64;
        while (self.peer0.confirmed_frame() < target_end_frame
            || self.peer1.confirmed_frame() < target_end_frame)
            && ticks < max_ticks
        {
            ticks += 1;

            self.peer0.poll_remote_clients()?;
            self.peer1.poll_remote_clients()?;

            // Advance Peer 0 if below target_end_frame and within prediction window.
            if self.peer0.state().frame_number < target_end_frame {
                let sample_frame = self
                    .peer0
                    .state()
                    .frame_number
                    .saturating_add(1)
                    .saturating_add(self.input_delay);
                let btns = input_fn(sample_frame)[0].buttons;
                self.peer0.add_local_input(btns)?;
                match self.peer0.advance_frame() {
                    Ok(_) => {}
                    Err(RollbackError::PredictionThresholdReached { .. }) => {
                        // Peer 0 is stalled waiting for Peer 1's delayed packets;
                        // poll & tick network until packet burst clears.
                    }
                    Err(e) => return Err(e),
                }
            } else {
                self.peer0.finalize_and_verify()?;
            }

            // Advance Peer 1 if below target_end_frame and within prediction window.
            if self.peer1.state().frame_number < target_end_frame {
                let sample_frame = self
                    .peer1
                    .state()
                    .frame_number
                    .saturating_add(1)
                    .saturating_add(self.input_delay);
                let btns = input_fn(sample_frame)[1].buttons;
                self.peer1.add_local_input(btns)?;
                match self.peer1.advance_frame() {
                    Ok(_) => {}
                    Err(RollbackError::PredictionThresholdReached { .. }) => {}
                    Err(e) => return Err(e),
                }
            } else {
                self.peer1.finalize_and_verify()?;
            }

            // Advance clean forward reference up to the highest frame reached by either peer.
            let frontier = self
                .peer0
                .state()
                .frame_number
                .max(self.peer1.state().frame_number)
                .min(target_end_frame);
            while self.baseline.frame_number < frontier {
                let next_f = self.baseline.frame_number + 1;
                let ref_inputs = if next_f <= start_frame.saturating_add(self.input_delay) {
                    [
                        InputPacket::new(next_f, 0, 0),
                        InputPacket::new(next_f, 1, 0),
                    ]
                } else {
                    input_fn(next_f)
                };
                let snap = step(&mut self.baseline, ref_inputs);
                self.reference_checksums.insert(next_f, snap.checksum);
            }

            // Verify every newly confirmed frame on Peer 0 and Peer 1 against the reference!
            self.verify_newly_confirmed_frames()?;

            if let Some(err) = self.peer0.desync() {
                return Err(err);
            }
            if let Some(err) = self.peer1.desync() {
                return Err(err);
            }

            self.net.advance_tick();
        }

        // Drain a few extra ticks so trailing ChecksumReports arrive and get checked.
        for _ in 0..32 {
            self.peer0.poll_remote_clients()?;
            self.peer1.poll_remote_clients()?;
            self.peer0.finalize_and_verify()?;
            self.peer1.finalize_and_verify()?;
            self.verify_newly_confirmed_frames()?;
            if let Some(err) = self.peer0.desync() {
                return Err(err);
            }
            if let Some(err) = self.peer1.desync() {
                return Err(err);
            }
            self.net.advance_tick();
        }

        if self.peer0.confirmed_frame() < target_end_frame
            || self.peer1.confirmed_frame() < target_end_frame
        {
            return Err(RollbackError::PredictionThresholdReached {
                current_frame: self
                    .peer0
                    .state()
                    .frame_number
                    .min(self.peer1.state().frame_number),
                confirmed_frame: self
                    .peer0
                    .confirmed_frame()
                    .min(self.peer1.confirmed_frame()),
                max_prediction_window: self.peer0.config().max_prediction_window,
            });
        }

        // Final exact GameState equality check across Reference == Peer 0 == Peer 1.
        if self.peer0.state().checksum != self.baseline.checksum {
            return Err(RollbackError::DesyncDetected {
                frame: target_end_frame,
                expected_checksum: self.baseline.checksum,
                actual_checksum: self.peer0.state().checksum,
            });
        }
        if self.peer1.state().checksum != self.baseline.checksum {
            return Err(RollbackError::DesyncDetected {
                frame: target_end_frame,
                expected_checksum: self.baseline.checksum,
                actual_checksum: self.peer1.state().checksum,
            });
        }

        let s0 = self.peer0.stats();
        let s1 = self.peer1.stats();

        Ok(SyncTestReport {
            frames_simulated: total_frames,
            total_rollbacks: s0.total_rollbacks.saturating_add(s1.total_rollbacks),
            max_rollback_depth: s0.max_rollback_depth.max(s1.max_rollback_depth),
            total_resimulated_frames: s0
                .total_resimulated_frames
                .saturating_add(s1.total_resimulated_frames),
            desync_count: s0.desyncs_detected.saturating_add(s1.desyncs_detected),
            checksum_verifications: self
                .reference_frame_verifications
                .saturating_add(s0.checksum_checks_passed)
                .saturating_add(s1.checksum_checks_passed),
            p1_packets_sent: s0.packets_sent,
            p2_packets_sent: s1.packets_sent,
            final_checksum: self.baseline.checksum,
        })
    }

    fn verify_newly_confirmed_frames(&mut self) -> Result<(), RollbackError> {
        let p0_conf = self.peer0.confirmed_frame();
        if p0_conf > self.verified_p0_up_to {
            for f in (self.verified_p0_up_to + 1)..=p0_conf {
                if let (Some(expected), Some(actual)) = (
                    self.reference_checksums.get(f),
                    self.peer0.confirmed_checksum(f),
                ) {
                    if expected != actual {
                        return Err(RollbackError::DesyncDetected {
                            frame: f,
                            expected_checksum: expected,
                            actual_checksum: actual,
                        });
                    }
                    self.reference_frame_verifications =
                        self.reference_frame_verifications.saturating_add(1);
                }
            }
            self.verified_p0_up_to = p0_conf;
        }

        let p1_conf = self.peer1.confirmed_frame();
        if p1_conf > self.verified_p1_up_to {
            for f in (self.verified_p1_up_to + 1)..=p1_conf {
                if let (Some(expected), Some(actual)) = (
                    self.reference_checksums.get(f),
                    self.peer1.confirmed_checksum(f),
                ) {
                    if expected != actual {
                        return Err(RollbackError::DesyncDetected {
                            frame: f,
                            expected_checksum: expected,
                            actual_checksum: actual,
                        });
                    }
                    self.reference_frame_verifications =
                        self.reference_frame_verifications.saturating_add(1);
                }
            }
            self.verified_p1_up_to = p1_conf;
        }

        Ok(())
    }

    /// Borrow Peer 0's [`P2PSession`].
    #[inline]
    pub fn peer0(&self) -> &P2PSession<SimulatedSocket> {
        &self.peer0
    }

    /// Borrow Peer 1's [`P2PSession`].
    #[inline]
    pub fn peer1(&self) -> &P2PSession<SimulatedSocket> {
        &self.peer1
    }

    /// Borrow the underlying [`SimulatedNetwork`].
    #[inline]
    pub fn network(&self) -> &SimulatedNetwork {
        &self.net
    }

    /// Borrow the clean forward reference [`GameState`].
    #[inline]
    pub fn baseline_state(&self) -> &GameState {
        &self.baseline
    }
}

/// Deterministic synthetic input sequence exercising movement, jumps, SOCD cleaning,
/// Overclock Kinetic Guard, Surge Dash, Breach Impact, and combat buttons.
pub fn deterministic_test_inputs(frame: u64) -> [InputPacket; MAX_FIGHTERS] {
    let p1 = match frame % 16 {
        0..=2 => input_bits::RIGHT,
        3 => input_bits::RIGHT | input_bits::LP,
        4..=5 => input_bits::MP | input_bits::MK,
        6 => input_bits::UP | input_bits::RIGHT,
        7 => input_bits::LEFT | input_bits::RIGHT, // SOCD neutral test
        8..=9 => input_bits::LEFT,
        10 => input_bits::DOWN | input_bits::LK,
        11 => input_bits::MACRO_BREACH,
        12..=13 => input_bits::DOWN,
        14 => input_bits::HP,
        _ => input_bits::MACRO_DASH,
    };

    let p2 = match frame % 13 {
        0..=2 => input_bits::LEFT,
        3 => input_bits::LEFT | input_bits::MP,
        4 => input_bits::MACRO_THROW,
        5 => input_bits::UP | input_bits::LEFT,
        6..=7 => input_bits::MP | input_bits::MK,
        8 => input_bits::UP | input_bits::DOWN, // SOCD neutral test
        9..=10 => input_bits::RIGHT,
        11 => input_bits::HK,
        _ => input_bits::MACRO_DASH,
    };

    [
        InputPacket::new(frame, 0, p1),
        InputPacket::new(frame, 1, p2),
    ]
}

/// Execute a deterministic forced rollback sync-test across `total_frames`,
/// forcing a `rollback_depth`-frame restore & fast-forward on every eligible frame
/// and asserting exact checksum parity against a clean forward baseline.
pub fn run_forced_rollback_sync_test(
    p1_fighter_id: u32,
    p2_fighter_id: u32,
    total_frames: u64,
    rollback_depth: u64,
) -> Result<u64, RollbackError> {
    let report = run_forced_rollback_sync_test_with_inputs(
        GameState::new_match(p1_fighter_id, p2_fighter_id),
        total_frames,
        rollback_depth,
        deterministic_test_inputs,
    )?;
    Ok(report.final_checksum)
}

/// Execute a forced rollback sync-test with a caller-supplied initial [`GameState`]
/// and per-frame input generator (used by `tools/qa-sim` for custom fighter replays).
pub fn run_forced_rollback_sync_test_with_inputs<F>(
    initial_state: GameState,
    total_frames: u64,
    rollback_depth: u64,
    mut input_fn: F,
) -> Result<SyncTestReport, RollbackError>
where
    F: FnMut(u64) -> [InputPacket; MAX_FIGHTERS],
{
    let mut harness = ForcedRollbackHarness::new(initial_state, rollback_depth)?;
    let start_frame = initial_state.frame_number;
    for offset in 1..=total_frames {
        let frame = start_frame.saturating_add(offset);
        let inputs = input_fn(frame);
        harness.step_frame(inputs)?;
    }
    Ok(harness.report())
}

/// Execute a two-peer P2P rollback sync-test over [`SimulatedNetwork`] with default
/// deterministic inputs, comparing Reference == Peer 0 == Peer 1 frame-by-frame.
pub fn run_p2p_rollback_sync_test(
    p1_fighter_id: u32,
    p2_fighter_id: u32,
    total_frames: u64,
    config: P2PSyncTestConfig,
) -> Result<SyncTestReport, RollbackError> {
    run_p2p_rollback_sync_test_with_inputs(
        GameState::new_match(p1_fighter_id, p2_fighter_id),
        total_frames,
        config,
        deterministic_test_inputs,
    )
}

/// Execute a two-peer P2P rollback sync-test with custom initial [`GameState`] and
/// per-frame input generator.
pub fn run_p2p_rollback_sync_test_with_inputs<F>(
    initial_state: GameState,
    total_frames: u64,
    config: P2PSyncTestConfig,
    input_fn: F,
) -> Result<SyncTestReport, RollbackError>
where
    F: FnMut(u64) -> [InputPacket; MAX_FIGHTERS],
{
    let mut harness = P2PSyncTestHarness::new(initial_state, config)?;
    harness.run_frames(total_frames, input_fn)
}

/// Execute a two-peer rollback match over real non-blocking OS UDP loopback sockets
/// (`127.0.0.1:0`), verifying zero desyncs and exact checksum parity against a clean
/// forward reference.
pub fn run_udp_loopback_sync_test(
    p1_fighter_id: u32,
    p2_fighter_id: u32,
    total_frames: u64,
) -> Result<SyncTestReport, RollbackError> {
    run_udp_loopback_sync_test_with_inputs(
        GameState::new_match(p1_fighter_id, p2_fighter_id),
        total_frames,
        deterministic_test_inputs,
    )
}

/// Execute a real OS UDP loopback rollback match with a custom initial [`GameState`]
/// and per-frame input generator.
pub fn run_udp_loopback_sync_test_with_inputs<F>(
    initial_state: GameState,
    total_frames: u64,
    mut input_fn: F,
) -> Result<SyncTestReport, RollbackError>
where
    F: FnMut(u64) -> [InputPacket; MAX_FIGHTERS],
{
    let (sock0, sock1) = UdpPeerSocket::pair_loopback().map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            RollbackError::Transport(crate::TransportError::PermissionDenied)
        } else {
            RollbackError::Transport(crate::TransportError::IoError)
        }
    })?;

    let mut cfg0 = SessionConfig::for_player(0);
    cfg0.max_prediction_window = 8;
    cfg0.snapshot_capacity = 32;
    cfg0.input_delay = 0;
    cfg0.desync_check_interval = 1;
    cfg0.sync_packets_required = 3;
    cfg0.disconnect_timeout_ticks = 0;

    let mut cfg1 = cfg0;
    cfg1.local_player = 1;

    let mut peer0 = P2PSession::new(initial_state, cfg0, sock0)?;
    let mut peer1 = P2PSession::new(initial_state, cfg1, sock1)?;
    let mut baseline = initial_state;
    let mut ref_checksums: ChecksumRing<256> = ChecksumRing::new();
    let mut verified_p0 = initial_state.frame_number;
    let mut verified_p1 = initial_state.frame_number;
    let mut ref_verifications = 0u64;

    // 1. Complete UDP SyncRequest/SyncReply handshake.
    for _ in 0..2_000 {
        peer0.poll_remote_clients()?;
        peer1.poll_remote_clients()?;
        if peer0.session_state() == SessionState::Running
            && peer1.session_state() == SessionState::Running
        {
            break;
        }
        std::thread::yield_now();
    }
    if peer0.session_state() != SessionState::Running
        || peer1.session_state() != SessionState::Running
    {
        return Err(RollbackError::NotSynchronized);
    }

    let target_end = initial_state.frame_number.saturating_add(total_frames);
    let max_iters = total_frames.saturating_mul(40).saturating_add(4_000);

    for iter in 0..max_iters {
        if peer0.confirmed_frame() >= target_end && peer1.confirmed_frame() >= target_end {
            break;
        }

        peer0.poll_remote_clients()?;
        peer1.poll_remote_clients()?;

        // Intentionally stagger Peer 1 slightly behind Peer 0 every 12 iterations so
        // real UDP loopback exercises genuine prediction & rollback paths as well!
        if peer0.state().frame_number < target_end {
            let f0 = peer0.state().frame_number + 1;
            let b0 = input_fn(f0)[0].buttons;
            peer0.add_local_input(b0)?;
            match peer0.advance_frame() {
                Ok(_) | Err(RollbackError::PredictionThresholdReached { .. }) => {}
                Err(e) => return Err(e),
            }
        } else {
            peer0.finalize_and_verify()?;
        }

        let stagger_p1 = iter % 12 < 5 && peer1.state().frame_number + 6 < target_end;
        if !stagger_p1 {
            if peer1.state().frame_number < target_end {
                let f1 = peer1.state().frame_number + 1;
                let b1 = input_fn(f1)[1].buttons;
                peer1.add_local_input(b1)?;
                match peer1.advance_frame() {
                    Ok(_) | Err(RollbackError::PredictionThresholdReached { .. }) => {}
                    Err(e) => return Err(e),
                }
            } else {
                peer1.finalize_and_verify()?;
            }
        }

        let frontier = peer0
            .state()
            .frame_number
            .max(peer1.state().frame_number)
            .min(target_end);
        while baseline.frame_number < frontier {
            let nf = baseline.frame_number + 1;
            let snap = step(&mut baseline, input_fn(nf));
            ref_checksums.insert(nf, snap.checksum);
        }

        while verified_p0 < peer0.confirmed_frame() {
            verified_p0 += 1;
            if let (Some(exp), Some(act)) = (
                ref_checksums.get(verified_p0),
                peer0.confirmed_checksum(verified_p0),
            ) {
                if exp != act {
                    return Err(RollbackError::DesyncDetected {
                        frame: verified_p0,
                        expected_checksum: exp,
                        actual_checksum: act,
                    });
                }
                ref_verifications += 1;
            }
        }

        while verified_p1 < peer1.confirmed_frame() {
            verified_p1 += 1;
            if let (Some(exp), Some(act)) = (
                ref_checksums.get(verified_p1),
                peer1.confirmed_checksum(verified_p1),
            ) {
                if exp != act {
                    return Err(RollbackError::DesyncDetected {
                        frame: verified_p1,
                        expected_checksum: exp,
                        actual_checksum: act,
                    });
                }
                ref_verifications += 1;
            }
        }

        if let Some(err) = peer0.desync() {
            return Err(err);
        }
        if let Some(err) = peer1.desync() {
            return Err(err);
        }
    }

    // Drain trailing UDP packets & checksums.
    for _ in 0..100 {
        peer0.poll_remote_clients()?;
        peer1.poll_remote_clients()?;
        peer0.finalize_and_verify()?;
        peer1.finalize_and_verify()?;
        if let Some(err) = peer0.desync() {
            return Err(err);
        }
        if let Some(err) = peer1.desync() {
            return Err(err);
        }
        std::thread::yield_now();
    }

    if peer0.state().checksum != baseline.checksum {
        return Err(RollbackError::DesyncDetected {
            frame: target_end,
            expected_checksum: baseline.checksum,
            actual_checksum: peer0.state().checksum,
        });
    }
    if peer1.state().checksum != baseline.checksum {
        return Err(RollbackError::DesyncDetected {
            frame: target_end,
            expected_checksum: baseline.checksum,
            actual_checksum: peer1.state().checksum,
        });
    }

    let s0 = peer0.stats();
    let s1 = peer1.stats();
    Ok(SyncTestReport {
        frames_simulated: total_frames,
        total_rollbacks: s0.total_rollbacks.saturating_add(s1.total_rollbacks),
        max_rollback_depth: s0.max_rollback_depth.max(s1.max_rollback_depth),
        total_resimulated_frames: s0
            .total_resimulated_frames
            .saturating_add(s1.total_resimulated_frames),
        desync_count: s0.desyncs_detected.saturating_add(s1.desyncs_detected),
        checksum_verifications: ref_verifications
            .saturating_add(s0.checksum_checks_passed)
            .saturating_add(s1.checksum_checks_passed),
        p1_packets_sent: s0.packets_sent,
        p2_packets_sent: s1.packets_sent,
        final_checksum: baseline.checksum,
    })
}
