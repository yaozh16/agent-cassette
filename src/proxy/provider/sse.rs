use bytes::Bytes;
use futures::{Stream, StreamExt};

use crate::common::helpers::error::{Error, Result};

pub(super) struct SseFrame {
    pub event: Option<String>,
    pub data: Vec<String>,
    pub observed_at_us: u64,
}

struct DecoderState<S> {
    stream: std::pin::Pin<Box<S>>,
    buffer: Vec<u8>,
    event: Option<String>,
    data: Vec<String>,
    eof: bool,
    observed_at_us: u64,
}

/// 将任意 HTTP 字节分块解码为逻辑 SSE 帧。
///
/// 网络 chunk 与 SSE 帧没有一一对应关系：一个 chunk 可以包含多个帧，一个帧也可以
/// 横跨多个 chunk。因此每次读取网络前必须先排空已有缓冲区，EOF 时也必须刷新末帧。
pub(super) fn decode_frames<S>(stream: S) -> impl Stream<Item = Result<SseFrame>> + Send
where
    S: Stream<Item = std::result::Result<Bytes, reqwest::Error>> + Send + 'static,
{
    let state = DecoderState {
        stream: Box::pin(stream),
        buffer: Vec::new(),
        event: None,
        data: Vec::new(),
        eof: false,
        observed_at_us: 0,
    };
    futures::stream::unfold(state, |mut state| async move {
        loop {
            while let Some(pos) = state.buffer.iter().position(|byte| *byte == b'\n') {
                let mut line = state.buffer.drain(..=pos).collect::<Vec<_>>();
                line.pop();
                if line.last() == Some(&b'\r') {
                    line.pop();
                }
                // 只在完整行边界解码，避免多字节 UTF-8 字符跨网络 chunk 时被替换损坏。
                let line = String::from_utf8_lossy(&line);
                if line.is_empty() {
                    if state.event.is_some() || !state.data.is_empty() {
                        let frame = SseFrame {
                            event: state.event.take(),
                            data: std::mem::take(&mut state.data),
                            observed_at_us: state.observed_at_us,
                        };
                        return Some((Ok(frame), state));
                    }
                    continue;
                }
                if line.starts_with(':') {
                    continue;
                }
                if let Some(value) = line.strip_prefix("event:") {
                    state.event = Some(value.trim().to_string());
                } else if let Some(value) = line.strip_prefix("data:") {
                    state.data.push(value.trim().to_string());
                }
            }

            if state.eof {
                if !state.buffer.is_empty() {
                    // SSE 允许最后一行没有换行符；补换行后复用同一行解析路径。
                    state.buffer.push(b'\n');
                    continue;
                }
                if state.event.is_some() || !state.data.is_empty() {
                    let frame = SseFrame {
                        event: state.event.take(),
                        data: std::mem::take(&mut state.data),
                        observed_at_us: state.observed_at_us,
                    };
                    return Some((Ok(frame), state));
                }
                return None;
            }

            match state.stream.next().await {
                Some(Ok(bytes)) => {
                    state.observed_at_us = now_us();
                    state.buffer.extend_from_slice(bytes.as_ref());
                }
                Some(Err(error)) => {
                    state.eof = true;
                    return Some((
                        Err(Error::Provider(format!("provider stream: {error}"))),
                        state,
                    ));
                }
                None => state.eof = true,
            }
        }
    })
}

fn now_us() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_micros() as u64)
        .unwrap_or(0)
}
