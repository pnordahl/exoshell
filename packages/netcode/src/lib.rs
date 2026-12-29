#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic)]
#![deny(clippy::float_cmp)]
#![deny(missing_docs)]

//! **EXOSHELL** GGPO/GGRS-architecture rollback netcode & UDP peer-to-peer transport (`WS2`).
//!
//! Provides:
//! - [`P2PSession`]: Full GGPO/GGRS-faithful UDP peer-to-peer rollback session with
//!   configurable prediction/rollback window (`>= 7` frames), local input delay,
//!   repeat-last-input prediction, redundant sliding-window input transmission,
//!   cumulative ACK/resend, and live FNV-1a desync checksum verification.
//! - [`SnapshotRing`]: Pre-allocated flat POD [`GameState`] checkpoint ring buffer
//!   (`<= 64 KiB` compile-time checked) performing zero heap allocations during
//!   steady-state `advance_frame` / save / load / rollback ticks.
//! - [`UdpPeerSocket`] & [`SimulatedNetwork`]: Real non-blocking `std::net::UdpSocket`
//!   transport and deterministic fault-injecting loopback transport (latency, jitter,
//!   packet drop, duplication, reordering, and burst blackouts).
//! - [`RollbackSession`], [`ForcedRollbackHarness`], [`P2PSyncTestHarness`], and
//!   sync-test runners verifying 10,000-frame forced 7-frame rollback parity with
//!   0 desyncs and 0 steady-state heap allocations.

pub mod input_queue;
pub mod protocol;
pub mod session;
pub mod snapshot;
pub mod sync_test;
pub mod transport;

use exoshell_contracts::{FrameSnapshot, InputPacket, MAX_FIGHTERS};
use sim_core::{GameState, step};

pub use input_queue::{DEFAULT_INPUT_QUEUE_CAPACITY, InputQueue};
pub use protocol::{
    MAX_INPUT_BATCH, MAX_PACKET_BYTES, NetMessage, NetPayload, PROTOCOL_MAGIC, PROTOCOL_VERSION,
    PacketHeader, ProtocolError, decode_message, encode_message,
};
pub use session::{
    CHECKSUM_HISTORY_CAPACITY, DEFAULT_MAX_ROLLBACK_FRAMES, DEFAULT_SNAPSHOT_CAPACITY, P2PSession,
    SessionConfig, SessionEvent, SessionRequest, SessionState, SessionStats,
};
pub use snapshot::SnapshotRing;
pub use sync_test::{
    ForcedRollbackHarness, P2PSyncTestConfig, P2PSyncTestHarness, SyncTestReport,
    deterministic_test_inputs, run_forced_rollback_sync_test,
    run_forced_rollback_sync_test_with_inputs, run_p2p_rollback_sync_test,
    run_p2p_rollback_sync_test_with_inputs, run_udp_loopback_sync_test,
    run_udp_loopback_sync_test_with_inputs,
};
pub use transport::{
    NetworkStats, PacketTransport, SimulatedLinkConfig, SimulatedNetwork, SimulatedSocket,
    TransportError, UdpPeerSocket,
};

/// Error returned when a rollback restore, P2P session step, or sync-test check fails.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum RollbackError {
    /// Requested restore frame is no longer retained in the checkpoint ring buffer.
    CheckpointMissing {
        /// Frame requested for restore.
        target_frame: u64,
    },
    /// Replayed or remote state checksum diverged from the baseline checksum.
    DesyncDetected {
        /// Frame number where divergence occurred.
        frame: u64,
        /// Baseline / local expected FNV-1a checksum.
        expected_checksum: u64,
        /// Replayed / remote actual FNV-1a checksum.
        actual_checksum: u64,
    },
    /// Invalid session or harness configuration.
    InvalidConfig(&'static str),
    /// Session has not finished initial peer synchronization handshake.
    NotSynchronized,
    /// Session transitioned to disconnected due to peer timeout.
    Disconnected,
    /// Local input was not submitted before advancing to `frame`.
    LocalInputMissing {
        /// Frame lacking local input.
        frame: u64,
    },
    /// Local peer reached `max_prediction_window` frames ahead of confirmed remote input.
    PredictionThresholdReached {
        /// Current local simulation frame.
        current_frame: u64,
        /// Highest mutually confirmed frame.
        confirmed_frame: u64,
        /// Configured maximum prediction window.
        max_prediction_window: usize,
    },
    /// Underlying packet transport error.
    Transport(TransportError),
    /// Wire protocol serialization or deserialization error.
    Protocol(ProtocolError),
}

/// Fixed-capacity local GGPO/GGRS-compatible rollback checkpoint ring session.
///
/// Pre-allocates its `DEPTH`-slot [`SnapshotRing`] slab once in [`Self::new`] so
/// steady-state `advance_frame`, `save_checkpoint`, and `rollback_and_resimulate`
/// execute with strictly zero heap allocations and zero risk of stack overflow
/// even when `GameState` approaches its 64 KiB POD ceiling.
pub struct RollbackSession<const DEPTH: usize = DEFAULT_MAX_ROLLBACK_FRAMES> {
    state: GameState,
    snapshots: SnapshotRing,
    input_history: [Option<(u64, [InputPacket; MAX_FIGHTERS])>; DEPTH],
    rollback_count: u64,
    max_rollback_depth: u64,
}

impl<const DEPTH: usize> RollbackSession<DEPTH> {
    /// Initialize a new rollback session with the given initial [`GameState`].
    pub fn new(initial_state: GameState) -> Self {
        let snapshots = SnapshotRing::new(DEPTH, initial_state);
        Self {
            state: initial_state,
            snapshots,
            input_history: [None; DEPTH],
            rollback_count: 0,
            max_rollback_depth: 0,
        }
    }

    /// Borrow the active simulation [`GameState`].
    #[inline]
    pub fn state(&self) -> &GameState {
        &self.state
    }

    /// Current FNV-1a `u64` state checksum.
    #[inline]
    pub fn state_checksum(&self) -> u64 {
        self.state.checksum
    }

    /// Total number of rollbacks performed by this session.
    #[inline]
    pub fn rollback_count(&self) -> u64 {
        self.rollback_count
    }

    /// Deepest rollback (in frames resimulated) performed by this session.
    #[inline]
    pub fn max_rollback_depth(&self) -> u64 {
        self.max_rollback_depth
    }

    /// Look up the retained [`GameState`] checkpoint for `frame`, if present.
    #[inline]
    pub fn checkpoint(&self, frame: u64) -> Option<&GameState> {
        self.snapshots.load(frame)
    }

    /// Save the current [`GameState`] into the fixed checkpoint ring buffer.
    #[inline]
    pub fn save_checkpoint(&mut self) {
        self.snapshots.save(&self.state);
    }

    /// Advance one 60 FPS frame, recording inputs and saving the post-step checkpoint.
    ///
    /// Performs zero heap allocations.
    pub fn advance_frame(&mut self, inputs: [InputPacket; MAX_FIGHTERS]) -> FrameSnapshot {
        let snap = step(&mut self.state, inputs);
        let slot = (snap.frame_number as usize) % DEPTH;
        self.input_history[slot] = Some((snap.frame_number, inputs));
        self.save_checkpoint();
        snap
    }

    /// Restore checkpoint `target_frame` and deterministically fast-forward using
    /// confirmed inputs from `target_frame + 1` through `current_frame`.
    ///
    /// Performs zero heap allocations.
    pub fn rollback_and_resimulate(
        &mut self,
        target_frame: u64,
        override_inputs: &[(u64, [InputPacket; MAX_FIGHTERS])],
    ) -> Result<FrameSnapshot, RollbackError> {
        let end_frame = self.state.frame_number;
        let saved_state = self
            .snapshots
            .load_copy(target_frame)
            .ok_or(RollbackError::CheckpointMissing { target_frame })?;

        // Restore exact POD checkpoint in O(1) flat copy.
        self.state = saved_state;

        // Apply any newly confirmed inputs into history.
        for &(f, inp) in override_inputs {
            let s = (f as usize) % DEPTH;
            self.input_history[s] = Some((f, inp));
        }

        // Fast-forward from target_frame + 1 ..= end_frame.
        let mut last_snap = self.state.to_snapshot();
        for f in (target_frame + 1)..=end_frame {
            let s = (f as usize) % DEPTH;
            let inputs = match self.input_history[s] {
                Some((hist_f, inp)) if hist_f == f => inp,
                _ => [InputPacket::new(f, 0, 0), InputPacket::new(f, 1, 0)],
            };
            last_snap = step(&mut self.state, inputs);
            self.save_checkpoint();
        }

        let depth = end_frame.saturating_sub(target_frame);
        self.rollback_count = self.rollback_count.saturating_add(1);
        if depth > self.max_rollback_depth {
            self.max_rollback_depth = depth;
        }

        Ok(last_snap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use exoshell_contracts::input_bits;

    #[test]
    fn forced_7_frame_rollback_sync_test_10000_frames_zero_desyncs() {
        let report = run_forced_rollback_sync_test_with_inputs(
            GameState::new_match(1, 3),
            10_000,
            7,
            deterministic_test_inputs,
        )
        .expect("10,000-frame forced 7-frame rollback sync-test must produce zero desyncs");

        assert_eq!(report.frames_simulated, 10_000);
        assert_eq!(report.desync_count, 0);
        assert_eq!(report.max_rollback_depth, 7);
        assert_eq!(report.total_rollbacks, 10_000 - 7);
        assert_ne!(report.final_checksum, 0);

        // Verify legacy convenience API matches the exact same checksum.
        let legacy_cs = run_forced_rollback_sync_test(1, 3, 10_000, 7)
            .expect("legacy forced rollback API must match");
        assert_eq!(legacy_cs, report.final_checksum);
    }

    #[test]
    fn p2p_10000_frame_forced_7_frame_rollback_sync_test_zero_desyncs() {
        let cfg = P2PSyncTestConfig::preset_forced_7_frame_rollback();
        let report = run_p2p_rollback_sync_test(1, 3, 10_000, cfg)
            .expect("10,000-frame P2P forced 7-frame rollback sync-test must produce zero desyncs");

        assert_eq!(report.frames_simulated, 10_000);
        assert_eq!(report.desync_count, 0);
        assert!(
            report.total_rollbacks > 0,
            "must exercise real rollback resimulations"
        );
        assert!(
            report.max_rollback_depth >= 7,
            "expected max_rollback_depth >= 7, got {}",
            report.max_rollback_depth
        );
        assert!(report.checksum_verifications >= 20_000);
        assert_ne!(report.final_checksum, 0);

        // Must match the single-session clean forced rollback checksum bit-for-bit!
        let ref_cs = run_forced_rollback_sync_test(1, 3, 10_000, 7).expect("ref");
        assert_eq!(report.final_checksum, ref_cs);
    }

    #[test]
    fn p2p_jittery_network_with_input_delay_and_loss_zero_desyncs() {
        let cfg = P2PSyncTestConfig::preset_jittery_network();
        let report = run_p2p_rollback_sync_test(1, 3, 2_000, cfg)
            .expect("jittery P2P match with loss/reorder/dup/input_delay must have 0 desyncs");

        assert_eq!(report.frames_simulated, 2_000);
        assert_eq!(report.desync_count, 0);
        assert!(report.total_rollbacks > 0);
        assert!(report.checksum_verifications >= 4_000);
    }

    #[test]
    fn real_udp_loopback_p2p_rollback_sync_test_zero_desyncs() {
        let report = match run_udp_loopback_sync_test(1, 3, 1_000) {
            Ok(r) => r,
            Err(RollbackError::Transport(TransportError::PermissionDenied)) => {
                // Restricted OS sandbox blocks UDP sendto on loopback; simulated loopback
                // and fault-injection P2P suites still run unconditionally.
                return;
            }
            Err(other) => {
                panic!("real OS UDP loopback P2P rollback match must have 0 desyncs: {other:?}")
            }
        };

        assert_eq!(report.frames_simulated, 1_000);
        assert_eq!(report.desync_count, 0);
        assert!(report.p1_packets_sent > 0);
        assert!(report.p2_packets_sent > 0);

        let ref_cs = run_forced_rollback_sync_test(1, 3, 1_000, 7).expect("ref");
        assert_eq!(report.final_checksum, ref_cs);
    }

    #[test]
    fn prediction_threshold_stalls_and_recovers_cleanly_after_blackout() {
        let (net, sock0, sock1) = SimulatedNetwork::new(SimulatedLinkConfig {
            base_delay_ticks: 1,
            ..SimulatedLinkConfig::default()
        });
        let mut cfg0 = SessionConfig::for_player(0);
        cfg0.max_prediction_window = 7;
        cfg0.sync_packets_required = 0;
        cfg0.disconnect_timeout_ticks = 0;
        let mut cfg1 = cfg0;
        cfg1.local_player = 1;

        let init = GameState::new_match(1, 3);
        let mut p0 = P2PSession::new(init, cfg0, sock0).expect("p0");
        let mut p1 = P2PSession::new(init, cfg1, sock1).expect("p1");

        // Run 5 normal frames first.
        for f in 1..=5u64 {
            p0.poll_remote_clients().expect("poll p0");
            p1.poll_remote_clients().expect("poll p1");
            let inp = deterministic_test_inputs(f);
            p0.add_local_input(inp[0].buttons).expect("in p0");
            p1.add_local_input(inp[1].buttons).expect("in p1");
            p0.advance_frame().expect("step p0");
            p1.advance_frame().expect("step p1");
            net.advance_tick();
        }

        // Inject a 12-tick total blackout from Peer 1 -> Peer 0 to guarantee
        // Peer 0 hits PredictionThresholdReached at max_prediction_window = 7.
        net.inject_blackout(1, 12);
        let mut hit_threshold = false;
        let mut saw_load_request = false;
        for _ in 0..40 {
            p0.poll_remote_clients().expect("poll p0");
            p1.poll_remote_clients().expect("poll p1");

            let f0 = p0.state().frame_number + 1;
            p0.add_local_input(deterministic_test_inputs(f0)[0].buttons)
                .expect("in p0");
            match p0.advance_frame() {
                Ok(_) => {
                    if p0
                        .last_requests()
                        .iter()
                        .any(|r| matches!(r, Some(SessionRequest::LoadGameState { .. })))
                    {
                        saw_load_request = true;
                    }
                }
                Err(RollbackError::PredictionThresholdReached {
                    max_prediction_window,
                    ..
                }) => {
                    assert_eq!(max_prediction_window, 7);
                    hit_threshold = true;
                }
                Err(e) => panic!("unexpected p0 error: {e:?}"),
            }

            let f1 = p1.state().frame_number + 1;
            p1.add_local_input(deterministic_test_inputs(f1)[1].buttons)
                .expect("in p1");
            let _ = p1.advance_frame();
            net.advance_tick();
        }

        assert!(
            hit_threshold,
            "Peer 0 must hit PredictionThresholdReached during 12-tick blackout"
        );
        assert!(
            saw_load_request,
            "Peer 0 must emit LoadGameState request when blackout recovers"
        );
        assert_eq!(p0.desync(), None);
        assert_eq!(p1.desync(), None);
        assert!(p0.stats().max_rollback_depth >= 7);
    }

    #[test]
    fn disconnect_timeout_transitions_session_to_disconnected() {
        let (net, sock0, _sock1) = SimulatedNetwork::new(SimulatedLinkConfig::default());
        let mut cfg = SessionConfig::for_player(0);
        cfg.sync_packets_required = 0;
        cfg.disconnect_timeout_ticks = 5;

        let mut p0 = P2PSession::new(GameState::new_match(1, 3), cfg, sock0).expect("p0");
        for _ in 0..4 {
            p0.poll_remote_clients().expect("not timed out yet");
            net.advance_tick();
        }
        assert_eq!(p0.poll_remote_clients(), Err(RollbackError::Disconnected));
        assert_eq!(p0.session_state(), SessionState::Disconnected);
    }

    #[test]
    fn rejects_invalid_session_config_and_missing_checkpoint() {
        let mut bad = SessionConfig::for_player(2);
        assert!(matches!(
            bad.validate(),
            Err(RollbackError::InvalidConfig(_))
        ));

        bad = SessionConfig::for_player(0);
        bad.max_prediction_window = 0;
        assert!(matches!(
            bad.validate(),
            Err(RollbackError::InvalidConfig(_))
        ));

        bad = SessionConfig::for_player(0);
        bad.snapshot_capacity = bad.max_prediction_window;
        assert!(matches!(
            bad.validate(),
            Err(RollbackError::InvalidConfig(_))
        ));

        let mut sess: RollbackSession<8> = RollbackSession::new(GameState::new_match(1, 3));
        for f in 1..=12u64 {
            sess.advance_frame(deterministic_test_inputs(f));
        }
        assert_eq!(
            sess.rollback_and_resimulate(1, &[]),
            Err(RollbackError::CheckpointMissing { target_frame: 1 })
        );
    }

    #[test]
    fn detects_intentional_state_desync_via_checksum_exchange() {
        let (net, sock0, sock1) = SimulatedNetwork::new(SimulatedLinkConfig {
            base_delay_ticks: 1,
            ..SimulatedLinkConfig::default()
        });

        let mut cfg0 = SessionConfig::for_player(0);
        cfg0.sync_packets_required = 0;
        cfg0.desync_check_interval = 1;
        cfg0.disconnect_timeout_ticks = 0;
        let mut cfg1 = cfg0;
        cfg1.local_player = 1;

        let init = GameState::new_match(1, 3);
        let mut p0 = P2PSession::new(init, cfg0, sock0).expect("p0");
        let mut p1 = P2PSession::new(init, cfg1, sock1).expect("p1");

        let mut saw_desync = false;
        for f in 1..=30u64 {
            p0.poll_remote_clients().expect("poll p0");
            p1.poll_remote_clients().expect("poll p1");

            p0.add_local_input(input_bits::RIGHT).expect("in p0");
            p1.add_local_input(input_bits::LEFT).expect("in p1");
            p0.advance_frame().expect("step p0");
            p1.advance_frame().expect("step p1");

            // Intentionally corrupt Peer 0's HP on frame 10 to prove desync detection fires!
            if f == 10 {
                p0.corrupt_state_for_desync_test();
            }

            if p0.desync().is_some() || p1.desync().is_some() {
                saw_desync = true;
                break;
            }
            net.advance_tick();
        }

        assert!(
            saw_desync,
            "corrupting one peer's GameState must trigger DesyncDetected via FNV-1a checksum exchange"
        );
    }

    #[test]
    fn rollback_session_override_inputs_recovers_exact_state() {
        let init = GameState::new_match(1, 3);
        let mut baseline = init;
        let mut session: RollbackSession<16> = RollbackSession::new(init);

        // Advance 10 frames where P2 actually pressed LEFT on frame 4..=10,
        // but session initially predicted neutral (0) for P2.
        for f in 1..=10u64 {
            let p1 = InputPacket::new(f, 0, input_bits::RIGHT);
            let true_p2 = InputPacket::new(f, 1, if f >= 4 { input_bits::LEFT } else { 0 });
            let pred_p2 = InputPacket::new(f, 1, 0);

            step(&mut baseline, [p1, true_p2]);
            session.advance_frame([p1, pred_p2]);
        }

        assert_ne!(session.state().checksum, baseline.checksum);

        // Now deliver confirmed P2 inputs for frames 4..=10 and rollback to frame 3 (7-frame rollback!).
        let mut overrides = Vec::new();
        for f in 4..=10u64 {
            overrides.push((
                f,
                [
                    InputPacket::new(f, 0, input_bits::RIGHT),
                    InputPacket::new(f, 1, input_bits::LEFT),
                ],
            ));
        }
        let replayed = session
            .rollback_and_resimulate(3, &overrides)
            .expect("7-frame rollback with overrides must succeed");

        assert_eq!(replayed.checksum, baseline.checksum);
        assert_eq!(session.state(), &baseline);
        assert_eq!(session.rollback_count(), 1);
        assert_eq!(session.max_rollback_depth(), 7);
    }

    #[test]
    fn configurable_rollback_window_12_frames_works() {
        let report = run_forced_rollback_sync_test_with_inputs(
            GameState::new_match(1, 3),
            500,
            12,
            deterministic_test_inputs,
        )
        .expect("12-frame rollback window must succeed with zero desyncs");
        assert_eq!(report.max_rollback_depth, 12);
        assert_eq!(report.desync_count, 0);
    }
}
