//! Binary frames over `Channel<Bin>` (REQ-F04-12, contracts/binary-frames.md). Little-endian.
use tauri::ipc::{InvokeResponseBody, IpcResponse};

pub const HEADER_LEN: usize = 16;
pub const MAGIC: [u8; 4] = *b"LRAW";
pub const VERSION: u16 = 1;
/// Larger payloads go through the `literaw://` protocol instead (contract §3).
pub const MAX_FRAME_LEN: usize = 32 * 1024 * 1024;
pub const KIND_HISTOGRAM: u8 = 1;
pub const KIND_LANDMARKS: u8 = 5;
pub const FLAG_LAST: u8 = 1;

/// Raw bytes for `Channel<Bin>`; a newtype because `InvokeResponseBody` has no `specta::Type` (CHG-010).
#[derive(Debug, Clone, specta::Type)]
#[specta(transparent)]
pub struct Bin(#[specta(type = specta_typescript::Any)] pub Vec<u8>);

impl IpcResponse for Bin {
    fn body(self) -> tauri::Result<InvokeResponseBody> {
        Ok(InvokeResponseBody::Raw(self.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameHeader {
    pub kind: u8,
    pub flags: u8,
    pub seq: u32,
    pub body_len: u32,
}

impl FrameHeader {
    #[must_use]
    pub fn encode(self) -> [u8; HEADER_LEN] {
        let mut h = [0; HEADER_LEN];
        h[0..4].copy_from_slice(&MAGIC);
        h[4..6].copy_from_slice(&VERSION.to_le_bytes());
        h[6] = self.kind;
        h[7] = self.flags;
        h[8..12].copy_from_slice(&self.seq.to_le_bytes());
        h[12..16].copy_from_slice(&self.body_len.to_le_bytes());
        h
    }

    /// Header of a whole frame; `None` on a bad magic, version or length.
    #[must_use]
    pub fn decode(frame: &[u8]) -> Option<Self> {
        let (h, body) = frame.split_first_chunk::<HEADER_LEN>()?;
        let header = Self {
            kind: h[6],
            flags: h[7],
            seq: u32::from_le_bytes([h[8], h[9], h[10], h[11]]),
            body_len: u32::from_le_bytes([h[12], h[13], h[14], h[15]]),
        };
        let ok = h[0..4] == MAGIC
            && u16::from_le_bytes([h[4], h[5]]) == VERSION
            && usize::try_from(header.body_len) == Ok(body.len());
        ok.then_some(header)
    }
}

/// Header + body; `None` if the frame would exceed [`MAX_FRAME_LEN`].
#[must_use]
pub fn frame(kind: u8, flags: u8, seq: u32, body: &[u8]) -> Option<Bin> {
    if body.len() > MAX_FRAME_LEN - HEADER_LEN {
        return None;
    }
    let header = FrameHeader {
        kind,
        flags,
        seq,
        body_len: u32::try_from(body.len()).ok()?,
    };
    let mut out = Vec::with_capacity(HEADER_LEN + body.len());
    out.extend_from_slice(&header.encode());
    out.extend_from_slice(body);
    Some(Bin(out))
}

/// Test-build demo: sends one all-zero HISTOGRAM frame.
// shortcut: not in `ipc::commands()`, so bindings.ts is unchanged; register it when TC-INT-IPC-008 needs it.
#[cfg(test)]
#[tauri::command]
#[allow(clippy::needless_pass_by_value)] // Tauri commands take `Channel` by value.
fn dev_debug_histogram_stream(
    on_frame: tauri::ipc::Channel<Bin>,
) -> Result<(), super::error::IpcError> {
    use super::error::{ErrorCode, IpcError};

    let mut body = Vec::new();
    body.extend_from_slice(&0u32.to_le_bytes()); // session_version
    body.extend_from_slice(&256u16.to_le_bytes()); // bins
    body.extend_from_slice(&4u16.to_le_bytes()); // channels: R, G, B, L
    body.resize(body.len() + 4 * 256 * 4, 0);
    let bin = frame(KIND_HISTOGRAM, FLAG_LAST, 0, &body)
        .ok_or_else(|| IpcError::new(ErrorCode::Unknown))?;
    on_frame
        .send(bin)
        .map_err(|_| IpcError::new(ErrorCode::Unknown))
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::sync::{Arc, Mutex};

    // Same bytes as `WIRE` in ui/src/lib/ipc/frames.test.ts.
    const WIRE: [u8; 19] = [
        0x4c, 0x52, 0x41, 0x57, 1, 0, 1, 1, 7, 0, 0, 0, 3, 0, 0, 0, 0xaa, 0xbb, 0xcc,
    ];

    // TC-UNIT-IPC-006
    #[test]
    fn wire_layout() {
        let bin = frame(KIND_HISTOGRAM, FLAG_LAST, 7, &[0xaa, 0xbb, 0xcc]).expect("small");
        assert_eq!(bin.0, WIRE);
    }

    // TC-UNIT-IPC-006
    #[test]
    fn broken_frames_are_rejected() {
        for (at, value) in [(0, 0), (4, 2), (5, 1), (12, 2), (12, 4)] {
            let mut bad = WIRE;
            bad[at] = value;
            assert_eq!(FrameHeader::decode(&bad), None, "byte {at} = {value}");
        }
        for len in 0..WIRE.len() {
            assert_eq!(FrameHeader::decode(&WIRE[..len]), None, "cut to {len}");
        }
        assert!(frame(1, 0, 0, &vec![0; MAX_FRAME_LEN - HEADER_LEN + 1]).is_none());
    }

    proptest! {
        // TC-UNIT-IPC-006
        #[test]
        fn round_trip(kind: u8, flags: u8, seq: u32, body in proptest::collection::vec(any::<u8>(), 0..512)) {
            let bin = frame(kind, flags, seq, &body).expect("small");
            let body_len = u32::try_from(body.len()).expect("small");
            prop_assert_eq!(
                FrameHeader::decode(&bin.0),
                Some(FrameHeader { kind, flags, seq, body_len })
            );
            prop_assert_eq!(&bin.0[HEADER_LEN..], &body[..]);
        }
    }

    #[test]
    fn demo_command_sends_histogram_frame() {
        fn typed<T: specta::Type>() {}
        typed::<tauri::ipc::Channel<Bin>>();

        let got = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&got);
        let channel = tauri::ipc::Channel::<Bin>::new(move |body| {
            if let InvokeResponseBody::Raw(bytes) = body {
                sink.lock().expect("lock").push(bytes);
            }
            Ok(())
        });
        dev_debug_histogram_stream(channel).expect("send");

        let frames = got.lock().expect("lock");
        assert_eq!(frames.len(), 1);
        // Per the §2 field layout; §3 says 4124, which does not match it (open question).
        assert_eq!(frames[0].len(), HEADER_LEN + 8 + 4 * 256 * 4);
        let header = FrameHeader::decode(&frames[0]).expect("valid");
        assert_eq!((header.kind, header.flags), (KIND_HISTOGRAM, FLAG_LAST));
    }
}
