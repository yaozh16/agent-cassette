use std::convert::Infallible;

use axum::body::Body;
use axum::http::Response;
use futures::{Stream, StreamExt};

use crate::common::contracts::protocol::SseEvent;
use crate::common::helpers::error::Result;

pub fn to_sse_response(
    stream: impl Stream<Item = Result<SseEvent>> + Send + 'static,
) -> Response<Body> {
    let body = Body::from_stream(stream.map(
        |item| -> std::result::Result<bytes::Bytes, Infallible> {
            match item {
                Ok(ev) => Ok(bytes::Bytes::from(ev.to_wire())),
                Err(e) => Ok(bytes::Bytes::from(format!("data: error: {e}\n\n"))),
            }
        },
    ));
    Response::builder()
        .header("content-type", "text/event-stream")
        .body(body)
        .unwrap()
}
