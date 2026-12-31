//! Incremental Connect framing. Only fragmented payloads need scratch storage.
use super::error::Result;
use serde_json::Value;

#[derive(Default)]
pub(crate) struct Decoder {
    header: [u8; 5],
    filled: usize,
    remaining: usize,
    scratch: Vec<u8>,
}

impl Decoder {
    pub(crate) fn feed(&mut self, bytes: &[u8]) -> Result<Option<Value>> {
        self.decode::<false, _>(bytes, |_| Ok(()))
    }

    pub(crate) fn decode<const DATA: bool, E: From<serde_json::Error>>(
        &mut self,
        mut bytes: &[u8],
        mut event: impl FnMut(&[u8]) -> std::result::Result<(), E>,
    ) -> std::result::Result<Option<Value>, E> {
        while !bytes.is_empty() {
            if self.filled < 5 {
                let n = (5 - self.filled).min(bytes.len());
                self.header[self.filled..self.filled + n].copy_from_slice(&bytes[..n]);
                self.filled += n;
                bytes = &bytes[n..];
                if self.filled < 5 {
                    break;
                }
                self.remaining = u32::from_be_bytes(self.header[1..].try_into().unwrap()) as usize;
            }
            let trailer = self.header[0] == 2;
            let n = self.remaining.min(bytes.len());
            let (part, rest) = bytes.split_at(n);
            bytes = rest;
            self.remaining -= n;
            if self.remaining != 0 {
                if DATA || trailer {
                    self.scratch.extend_from_slice(part);
                }
                break;
            }
            self.filled = 0;
            let frame = if self.scratch.is_empty() {
                part
            } else {
                self.scratch.extend_from_slice(part);
                &self.scratch
            };
            if trailer {
                let value = serde_json::from_slice(frame)?;
                self.scratch.clear();
                return Ok(Some(value));
            }
            if DATA {
                event(frame)?;
                self.scratch.clear();
            }
        }
        Ok(None)
    }
}
