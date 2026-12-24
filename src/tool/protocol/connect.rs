//! Inspect Connect end-stream errors without buffering the payload frames.
use super::super::contracts::Stream;
use crate::common::helpers::error::Error;
use futures::{future, StreamExt, TryStreamExt};

use crate::common::helpers::connect::Decoder;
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
