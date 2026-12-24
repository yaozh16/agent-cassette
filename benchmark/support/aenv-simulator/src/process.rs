//! Encode the Connect success stream once for all connections.
use bytes::{BufMut, Bytes, BytesMut};

pub(crate) fn start() -> Bytes {
    let mut stream = BytesMut::new();
    for (flags, payload) in [
        (0, r#"{"event":{"start":{"pid":1}}}"#),
        (0, r#"{"event":{"end":{"exitCode":0}}}"#),
        (2, "{}"),
    ] {
        stream.put_u8(flags);
        stream.put_u32(payload.len() as u32);
        stream.extend_from_slice(payload.as_bytes());
    }
    stream.freeze()
}
