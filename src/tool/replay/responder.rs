//! 匹配游标按会话隔离，同键调用按录制开始顺序消费。
use super::super::{
    contracts::{Events, Request, Response},
    trace::Call,
};
use crate::common::helpers::error::{Error, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use futures::{stream, StreamExt};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::{sleep_until, Instant};
pub(crate) struct Responder {
    remaining: Mutex<Vec<Arc<Call>>>,
    interval: Option<Duration>,
    events: Events,
}
impl Responder {
    pub fn new(calls: Vec<Arc<Call>>, events: Events, interval: Option<Duration>) -> Self {
        Self {
            remaining: Mutex::new(calls),
            interval,
            events,
        }
    }
    pub async fn call(&self, request: Request) -> Result<Response> {
        let call = {
            let mut calls = self.remaining.lock().unwrap();
            let index = calls
                .iter()
                .position(|c| super::matching::matches(&c.request, &request))
                .ok_or_else(|| {
                    self.events.emit(None, "miss", serde_json::json!({}));
                    Error::NotFound("no remaining matching tool call".into())
                })?;
            calls.remove(index)
        };
        let start = Instant::now();
        self.events.emit(
            Some(call.sequence),
            "matched",
            serde_json::json!({"status":call.status}),
        );
        let interval = self.interval;
        sleep_until(start + interval.unwrap_or(Duration::from_micros(call.headers_us))).await;
        let status = call.status;
        let headers = call.headers.clone();
        let body = stream::try_unfold((call, 0usize), move |(call, index)| async move {
            let Some(chunk) = call.chunks.get(index) else {
                if interval.is_none() {
                    sleep_until(start + Duration::from_micros(call.end_us)).await;
                }
                return Ok(None);
            };
            let delay = interval.map_or(Duration::from_micros(chunk.offset_us), |d| {
                d.saturating_mul((index + 1) as u32)
            });
            sleep_until(start + delay).await;
            let bytes = STANDARD
                .decode(&chunk.data)
                .map_err(|_| Error::Invalid("corrupt trace chunk".into()))?;
            Ok(Some((bytes.into(), (call, index + 1))))
        })
        .boxed();
        Ok(Response {
            status,
            headers,
            stream: body,
        })
    }
}
