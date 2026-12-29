//! Zero-allocation, endian-invariant wire protocol for EXOSHELL P2P rollback netcode.
//!
//! All multi-byte integers are serialized in little-endian order into fixed-capacity
//! stack buffers (`MAX_PACKET_BYTES`). No floating-point math, no heap allocations,
//! and no `HashMap`/`HashSet` structures are used.

/// Four-byte magic prefix identifying EXOSHELL netcode UDP datagrams.
pub const PROTOCOL_MAGIC: [u8; 4] = *b"PNCE";

/// Current wire protocol version.
pub const PROTOCOL_VERSION: u8 = 1;

/// Maximum redundant input frames carried in a single `Input` datagram.
///
/// 32 frames (> 0.5 seconds at 60 FPS) lets a peer recover instantaneously from
/// multi-frame packet loss bursts without waiting for an extra NACK round-trip.
pub const MAX_INPUT_BATCH: usize = 32;

/// Fixed wire buffer size large enough for any encoded [`NetMessage`].
pub const MAX_PACKET_BYTES: usize = 160;

// Header layout: magic(4) + version(1) + kind(1) + session_id(4) + sequence(4) = 14 bytes.
const HEADER_BYTES: usize = 14;
// Max Input payload: peer_frame(8) + ack_frame(8) + start_frame(8) + checksum_frame(8)
// + checksum(8) + count(1) + buttons(32 * 2) = 105 bytes.
const MAX_INPUT_PAYLOAD_BYTES: usize = 8 + 8 + 8 + 8 + 8 + 1 + (MAX_INPUT_BATCH * 2);
const _: () = assert!(HEADER_BYTES + MAX_INPUT_PAYLOAD_BYTES <= MAX_PACKET_BYTES);

/// Wire serialization or deserialization failure.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ProtocolError {
    /// Destination buffer is too small to hold the encoded datagram.
    BufferTooSmall,
    /// Datagram did not begin with [`PROTOCOL_MAGIC`].
    InvalidMagic,
    /// Datagram carried an unsupported protocol version.
    UnsupportedVersion(u8),
    /// Datagram carried an unrecognized packet type discriminant.
    UnknownPacketKind(u8),
    /// Datagram ended before all required payload bytes were present.
    TruncatedPayload,
    /// `Input` packet declared more inputs than [`MAX_INPUT_BATCH`].
    InvalidInputCount(u8),
}

/// Common header prefixed to every UDP datagram.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct PacketHeader {
    /// Match/session identifier used to filter stray datagrams.
    pub session_id: u32,
    /// Monotonically increasing sender packet sequence number.
    pub sequence: u32,
}

/// Discriminated GGPO/GGRS-style peer-to-peer message payload.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum NetPayload {
    /// Initial handshake request sent while synchronizing.
    SyncRequest {
        /// Deterministic token echoed back by the peer.
        random_request: u32,
    },
    /// Handshake reply echoing [`NetPayload::SyncRequest::random_request`].
    SyncReply {
        /// Echoed token from the received `SyncRequest`.
        random_reply: u32,
    },
    /// Redundant sliding window of local player inputs plus cumulative ACK and
    /// optional piggybacked confirmed-frame FNV-1a checksum.
    Input {
        /// Sender's current simulation frame number.
        peer_frame: u64,
        /// Highest contiguous remote input frame received by the sender.
        ack_frame: u64,
        /// Simulation frame of `buttons[0]`.
        start_frame: u64,
        /// Number of valid entries in `buttons` (`0..=MAX_INPUT_BATCH`).
        count: u8,
        /// Redundant SOCD-cleaned button masks for `start_frame..start_frame + count`.
        buttons: [u16; MAX_INPUT_BATCH],
        /// Confirmed frame index for `checksum` (`0` means no checksum attached).
        checksum_frame: u64,
        /// FNV-1a state checksum at `checksum_frame`.
        checksum: u64,
    },
    /// Explicit cumulative input acknowledgment.
    InputAck {
        /// Highest contiguous remote input frame received by the sender.
        ack_frame: u64,
        /// Sender's current simulation frame number.
        peer_frame: u64,
    },
    /// Explicit confirmed-frame FNV-1a checksum for live desync detection.
    ChecksumReport {
        /// Confirmed frame number.
        frame: u64,
        /// Deterministic FNV-1a `u64` state checksum at `frame`.
        checksum: u64,
    },
    /// Frame-advantage and RTT quality probe (integer-only).
    QualityReport {
        /// Signed local frame advantage (`local_frame - remote_frame`, clamped to `i8`).
        frame_advantage: i8,
        /// Integer ping token echoed back in [`NetPayload::QualityReply`].
        ping_token: u32,
    },
    /// Reply to [`NetPayload::QualityReport`].
    QualityReply {
        /// Echoed integer ping token.
        ping_token: u32,
    },
    /// Liveness heartbeat.
    KeepAlive,
}

/// Complete decoded peer-to-peer protocol datagram.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct NetMessage {
    /// Common wire header.
    pub header: PacketHeader,
    /// Message payload.
    pub payload: NetPayload,
}

const KIND_SYNC_REQUEST: u8 = 1;
const KIND_SYNC_REPLY: u8 = 2;
const KIND_INPUT: u8 = 3;
const KIND_INPUT_ACK: u8 = 4;
const KIND_CHECKSUM_REPORT: u8 = 5;
const KIND_QUALITY_REPORT: u8 = 6;
const KIND_QUALITY_REPLY: u8 = 7;
const KIND_KEEP_ALIVE: u8 = 8;

struct Cursor<'a> {
    buf: &'a mut [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a mut [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn write_bytes(&mut self, data: &[u8]) -> Result<(), ProtocolError> {
        let end = self
            .pos
            .checked_add(data.len())
            .ok_or(ProtocolError::BufferTooSmall)?;
        if end > self.buf.len() {
            return Err(ProtocolError::BufferTooSmall);
        }
        self.buf[self.pos..end].copy_from_slice(data);
        self.pos = end;
        Ok(())
    }

    fn write_u8(&mut self, v: u8) -> Result<(), ProtocolError> {
        self.write_bytes(&[v])
    }

    fn write_i8(&mut self, v: i8) -> Result<(), ProtocolError> {
        self.write_bytes(&v.to_le_bytes())
    }

    fn write_u16(&mut self, v: u16) -> Result<(), ProtocolError> {
        self.write_bytes(&v.to_le_bytes())
    }

    fn write_u32(&mut self, v: u32) -> Result<(), ProtocolError> {
        self.write_bytes(&v.to_le_bytes())
    }

    fn write_u64(&mut self, v: u64) -> Result<(), ProtocolError> {
        self.write_bytes(&v.to_le_bytes())
    }
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    fn read_exact<const N: usize>(&mut self) -> Result<[u8; N], ProtocolError> {
        let end = self
            .pos
            .checked_add(N)
            .ok_or(ProtocolError::TruncatedPayload)?;
        if end > self.buf.len() {
            return Err(ProtocolError::TruncatedPayload);
        }
        let mut out = [0u8; N];
        out.copy_from_slice(&self.buf[self.pos..end]);
        self.pos = end;
        Ok(out)
    }

    fn read_u8(&mut self) -> Result<u8, ProtocolError> {
        Ok(self.read_exact::<1>()?[0])
    }

    fn read_i8(&mut self) -> Result<i8, ProtocolError> {
        Ok(i8::from_le_bytes(self.read_exact::<1>()?))
    }

    fn read_u16(&mut self) -> Result<u16, ProtocolError> {
        Ok(u16::from_le_bytes(self.read_exact::<2>()?))
    }

    fn read_u32(&mut self) -> Result<u32, ProtocolError> {
        Ok(u32::from_le_bytes(self.read_exact::<4>()?))
    }

    fn read_u64(&mut self) -> Result<u64, ProtocolError> {
        Ok(u64::from_le_bytes(self.read_exact::<8>()?))
    }
}

/// Encode `msg` into `out` without heap allocation, returning the exact byte length written.
pub fn encode_message(msg: &NetMessage, out: &mut [u8]) -> Result<usize, ProtocolError> {
    let kind = match msg.payload {
        NetPayload::SyncRequest { .. } => KIND_SYNC_REQUEST,
        NetPayload::SyncReply { .. } => KIND_SYNC_REPLY,
        NetPayload::Input { .. } => KIND_INPUT,
        NetPayload::InputAck { .. } => KIND_INPUT_ACK,
        NetPayload::ChecksumReport { .. } => KIND_CHECKSUM_REPORT,
        NetPayload::QualityReport { .. } => KIND_QUALITY_REPORT,
        NetPayload::QualityReply { .. } => KIND_QUALITY_REPLY,
        NetPayload::KeepAlive => KIND_KEEP_ALIVE,
    };

    let mut cur = Cursor::new(out);
    cur.write_bytes(&PROTOCOL_MAGIC)?;
    cur.write_u8(PROTOCOL_VERSION)?;
    cur.write_u8(kind)?;
    cur.write_u32(msg.header.session_id)?;
    cur.write_u32(msg.header.sequence)?;

    match msg.payload {
        NetPayload::SyncRequest { random_request } => {
            cur.write_u32(random_request)?;
        }
        NetPayload::SyncReply { random_reply } => {
            cur.write_u32(random_reply)?;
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
            if (count as usize) > MAX_INPUT_BATCH {
                return Err(ProtocolError::InvalidInputCount(count));
            }
            cur.write_u64(peer_frame)?;
            cur.write_u64(ack_frame)?;
            cur.write_u64(start_frame)?;
            cur.write_u64(checksum_frame)?;
            cur.write_u64(checksum)?;
            cur.write_u8(count)?;
            for &b in buttons.iter().take(count as usize) {
                cur.write_u16(b)?;
            }
        }
        NetPayload::InputAck {
            ack_frame,
            peer_frame,
        } => {
            cur.write_u64(ack_frame)?;
            cur.write_u64(peer_frame)?;
        }
        NetPayload::ChecksumReport { frame, checksum } => {
            cur.write_u64(frame)?;
            cur.write_u64(checksum)?;
        }
        NetPayload::QualityReport {
            frame_advantage,
            ping_token,
        } => {
            cur.write_i8(frame_advantage)?;
            cur.write_u32(ping_token)?;
        }
        NetPayload::QualityReply { ping_token } => {
            cur.write_u32(ping_token)?;
        }
        NetPayload::KeepAlive => {}
    }

    Ok(cur.pos)
}

/// Decode a [`NetMessage`] from a raw UDP datagram slice without heap allocation.
pub fn decode_message(bytes: &[u8]) -> Result<NetMessage, ProtocolError> {
    let mut r = Reader::new(bytes);
    let magic = r.read_exact::<4>()?;
    if magic != PROTOCOL_MAGIC {
        return Err(ProtocolError::InvalidMagic);
    }
    let version = r.read_u8()?;
    if version != PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion(version));
    }
    let kind = r.read_u8()?;
    let session_id = r.read_u32()?;
    let sequence = r.read_u32()?;

    let payload = match kind {
        KIND_SYNC_REQUEST => NetPayload::SyncRequest {
            random_request: r.read_u32()?,
        },
        KIND_SYNC_REPLY => NetPayload::SyncReply {
            random_reply: r.read_u32()?,
        },
        KIND_INPUT => {
            let peer_frame = r.read_u64()?;
            let ack_frame = r.read_u64()?;
            let start_frame = r.read_u64()?;
            let checksum_frame = r.read_u64()?;
            let checksum = r.read_u64()?;
            let count = r.read_u8()?;
            if (count as usize) > MAX_INPUT_BATCH {
                return Err(ProtocolError::InvalidInputCount(count));
            }
            let mut buttons = [0u16; MAX_INPUT_BATCH];
            for slot in buttons.iter_mut().take(count as usize) {
                *slot = r.read_u16()?;
            }
            NetPayload::Input {
                peer_frame,
                ack_frame,
                start_frame,
                count,
                buttons,
                checksum_frame,
                checksum,
            }
        }
        KIND_INPUT_ACK => NetPayload::InputAck {
            ack_frame: r.read_u64()?,
            peer_frame: r.read_u64()?,
        },
        KIND_CHECKSUM_REPORT => NetPayload::ChecksumReport {
            frame: r.read_u64()?,
            checksum: r.read_u64()?,
        },
        KIND_QUALITY_REPORT => NetPayload::QualityReport {
            frame_advantage: r.read_i8()?,
            ping_token: r.read_u32()?,
        },
        KIND_QUALITY_REPLY => NetPayload::QualityReply {
            ping_token: r.read_u32()?,
        },
        KIND_KEEP_ALIVE => NetPayload::KeepAlive,
        other => return Err(ProtocolError::UnknownPacketKind(other)),
    };

    Ok(NetMessage {
        header: PacketHeader {
            session_id,
            sequence,
        },
        payload,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_all_message_variants() {
        let mut buttons = [0u16; MAX_INPUT_BATCH];
        buttons[0] = 0x0015;
        buttons[1] = 0x02AA;
        buttons[2] = 0x1008;

        let messages = [
            NetMessage {
                header: PacketHeader {
                    session_id: 7,
                    sequence: 1,
                },
                payload: NetPayload::SyncRequest {
                    random_request: 0xDEAD_BEEF,
                },
            },
            NetMessage {
                header: PacketHeader {
                    session_id: 7,
                    sequence: 2,
                },
                payload: NetPayload::SyncReply {
                    random_reply: 0xDEAD_BEEF,
                },
            },
            NetMessage {
                header: PacketHeader {
                    session_id: 7,
                    sequence: 3,
                },
                payload: NetPayload::Input {
                    peer_frame: 120,
                    ack_frame: 115,
                    start_frame: 118,
                    count: 3,
                    buttons,
                    checksum_frame: 110,
                    checksum: 0x1234_5678_9ABC_DEF0,
                },
            },
            NetMessage {
                header: PacketHeader {
                    session_id: 7,
                    sequence: 4,
                },
                payload: NetPayload::InputAck {
                    ack_frame: 120,
                    peer_frame: 121,
                },
            },
            NetMessage {
                header: PacketHeader {
                    session_id: 7,
                    sequence: 5,
                },
                payload: NetPayload::ChecksumReport {
                    frame: 100,
                    checksum: 0xCAFE_BABE_1122_3344,
                },
            },
            NetMessage {
                header: PacketHeader {
                    session_id: 7,
                    sequence: 6,
                },
                payload: NetPayload::QualityReport {
                    frame_advantage: -3,
                    ping_token: 42,
                },
            },
            NetMessage {
                header: PacketHeader {
                    session_id: 7,
                    sequence: 7,
                },
                payload: NetPayload::QualityReply { ping_token: 42 },
            },
            NetMessage {
                header: PacketHeader {
                    session_id: 7,
                    sequence: 8,
                },
                payload: NetPayload::KeepAlive,
            },
        ];

        let mut buf = [0u8; MAX_PACKET_BYTES];
        for msg in &messages {
            let len = encode_message(msg, &mut buf).expect("encode must succeed");
            assert!(len <= MAX_PACKET_BYTES);
            let decoded = decode_message(&buf[..len]).expect("decode must succeed");
            assert_eq!(*msg, decoded);
        }
    }

    #[test]
    fn rejects_malformed_packets() {
        let bad_magic = b"NOPE\x01\x08\x00\x00\x00\x01\x00\x00\x00\x01";
        assert_eq!(decode_message(bad_magic), Err(ProtocolError::InvalidMagic));

        let bad_ver = b"PNCE\x99\x08\x00\x00\x00\x01\x00\x00\x00\x01";
        assert_eq!(
            decode_message(bad_ver),
            Err(ProtocolError::UnsupportedVersion(0x99))
        );

        let truncated = b"PNCE\x01";
        assert_eq!(
            decode_message(truncated),
            Err(ProtocolError::TruncatedPayload)
        );
    }
}
