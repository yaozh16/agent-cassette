//! Inspect Connect end-stream errors without buffering the payload frames.
use super::super::contracts::Stream;
use crate::common::helpers::error::{Error, Result};
use futures::{future, StreamExt, TryStreamExt};

#[derive(Default)]
pub(crate) struct Decoder {
    header: Vec<u8>,
    remaining: usize,
    trailer: Vec<u8>,
}

impl Decoder {
    pub(crate) fn feed(&mut self, mut bytes: &[u8]) -> Result<Option<serde_json::Value>> {
        while !bytes.is_empty() {
            if self.header.len() < 5 {
                let n = (5 - self.header.len()).min(bytes.len());
                self.header.extend_from_slice(&bytes[..n]);
                bytes = &bytes[n..];
                if self.header.len() < 5 {
                    break;
                }
                self.remaining = u32::from_be_bytes(self.header[1..].try_into().unwrap()) as usize;
            }
            let n = self.remaining.min(bytes.len());
            if self.header[0] == 2 {
                self.trailer.extend_from_slice(&bytes[..n]);
            }
            self.remaining -= n;
            bytes = &bytes[n..];
            if self.remaining == 0 {
                if self.header[0] == 2 {
                    let result: serde_json::Value = serde_json::from_slice(&self.trailer)?;
                    self.trailer.clear();
                    self.header.clear();
                    return Ok(Some(result));
                }
                self.header.clear();
            }
        }
        Ok(None)
    }
}

pub(crate) fn observe_errors(stream: Stream) -> Stream {
    let mut decoder = Decoder::default();
    stream
        .and_then(move |chunk| {
            future::ready(decoder.feed(&chunk).and_then(|end| {
                if let Some(error) = end.as_ref().and_then(|v| v.get("error")) {
                    return Err(Error::Provider(format!(
                        "Connect stream failed ({})",
                        error["code"]
                    )));
                }
                Ok(chunk)
            }))
        })
        .boxed()
}
