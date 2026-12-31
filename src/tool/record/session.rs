//! 包装真实响应流，客户端中途断开时阻止封存不完整的 trace。
use super::super::{
    contracts::{Events, Execution, Request, Response},
    trace::{Call, Chunk, Manifest, Store},
};
use crate::common::helpers::error::{Error, Result};
use crate::common::helpers::time::{Clock, SystemClock};
use base64::{engine::general_purpose::STANDARD, Engine};
use futures::{stream, StreamExt, TryStreamExt};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};
use uuid::Uuid;

#[derive(Default)]
struct Progress {
    next: u64,
    active: usize,
    incomplete: bool,
    closed: bool,
}
pub(crate) struct Recording {
    id: Uuid,
    epoch: Instant,
    started_at_us: u64,
    sealing: tokio::sync::Mutex<()>,
    progress: Mutex<Progress>,
    store: Store,
    events: Events,
}
struct Pending {
    record: Arc<Recording>,
    complete: bool,
}
impl Drop for Pending {
    fn drop(&mut self) {
        let mut p = self.record.progress.lock().unwrap();
        p.active -= 1;
        p.incomplete |= !self.complete;
    }
}
impl Recording {
    pub async fn new(id: Uuid, store: Store, events: Events) -> Result<Arc<Self>> {
        store.begin(id).await?;
        Ok(Arc::new(Self {
            id,
            epoch: Instant::now(),
            started_at_us: SystemClock.now_us(),
            sealing: Default::default(),
            progress: Mutex::default(),
            store,
            events,
        }))
    }
    pub async fn seal(&self) -> Result<()> {
        let _writer = self.sealing.lock().await;
        let manifest = {
            let mut p = self.progress.lock().unwrap();
            if p.active != 0 {
                return Err(Error::Conflict("trace has unfinished calls".into()));
            }
            p.closed = true;
            Manifest {
                id: self.id,
                started_at_us: self.started_at_us,
                calls: p.next,
                complete: !p.incomplete,
            }
        };
        self.store.seal(manifest).await
    }
    pub async fn call(
        self: &Arc<Self>,
        exec: &dyn Execution,
        request: Request,
    ) -> Result<Response> {
        let (sequence, start_us, start) = {
            let mut p = self.progress.lock().unwrap();
            if p.closed {
                return Err(Error::Conflict("recording closed".into()));
            }
            let sequence = p.next;
            p.next += 1;
            p.active += 1;
            let now = Instant::now();
            (sequence, (now - self.epoch).as_micros() as u64, now)
        };
        let mut pending = Pending {
            record: self.clone(),
            complete: false,
        };
        self.events.emit(
            Some(sequence),
            "dispatch",
            serde_json::json!({"start_us":start_us}),
        );
        let response = exec.execute(&request).await?;
        let mut call = Call {
            sequence,
            start_us,
            request,
            status: response.status,
            headers: response.headers.clone(),
            headers_us: start.elapsed().as_micros() as u64,
            chunks: Vec::new(),
            end_us: 0,
        };
        if call.request.method == "HEAD" || matches!(call.status, 204 | 304) {
            call.end_us = start.elapsed().as_micros() as u64;
            self.store.append(self.id, &call).await?;
            pending.complete = true;
            self.events.emit(
                Some(sequence),
                "stored",
                serde_json::json!({"elapsed_us":call.end_us}),
            );
            return Ok(response);
        }
        let decoder = call
            .headers
            .get("content-type")
            .is_some_and(|ct| ct.contains("connect+"))
            .then(crate::common::helpers::connect::Decoder::default);
        let wrapped = stream::try_unfold(
            Some((response.stream, call, pending, decoder)),
            move |state| async move {
                let Some((mut body, mut call, mut pending, mut decoder)) = state else {
                    return Ok(None);
                };
                let bytes = body.try_next().await?;
                if bytes.is_none() && decoder.is_some() {
                    return Err(Error::Provider(
                        "missing Connect end-stream envelope".into(),
                    ));
                }
                if let Some(bytes) = &bytes {
                    call.chunks.push(Chunk {
                        offset_us: start.elapsed().as_micros() as u64,
                        data: STANDARD.encode(bytes),
                    });
                    let terminal = match &mut decoder {
                        Some(parser) => parser.feed(bytes)?.is_some(),
                        None => false,
                    };
                    if !terminal {
                        return Ok(Some((bytes.clone(), Some((body, call, pending, decoder)))));
                    }
                }
                call.end_us = start.elapsed().as_micros() as u64;
                // Clients may close the HTTP stream as soon as they receive the Connect trailer.
                pending
                    .record
                    .store
                    .append(pending.record.id, &call)
                    .await?;
                pending.complete = true;
                pending.record.events.emit(
                    Some(sequence),
                    "stored",
                    serde_json::json!({"elapsed_us":call.end_us}),
                );
                Ok(bytes.map(|bytes| (bytes, None)))
            },
        )
        .boxed();
        Ok(Response {
            status: response.status,
            headers: response.headers,
            stream: wrapped,
        })
    }
}
