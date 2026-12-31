//! Decode Connect process events incrementally, discarding stdout and stderr.
use super::{
    super::{execution::ReplayOptions, storage::Result},
    AgentEnvClient,
};
use crate::common::helpers::connect::Decoder;
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

fn number(value: &Value) -> Option<i64> {
    value.as_i64().or_else(|| value.as_str()?.parse().ok())
}

#[derive(Deserialize)]
struct Message {
    event: Option<Event>,
}

#[derive(Deserialize)]
struct Event {
    start: Option<Value>,
    end: Option<Value>,
}

impl AgentEnvClient {
    fn process(&self, sandbox: &Value, base: &reqwest::Request) -> Result<reqwest::RequestBuilder> {
        // Both request templates are bodyless and can always be cloned.
        let request = base.try_clone().unwrap();
        let mut request = reqwest::RequestBuilder::from_parts(self.http.clone(), request).header(
            "E2b-Sandbox-Id",
            sandbox["sandboxID"].as_str().ok_or("sandboxID")?,
        );
        if let Some(token) = sandbox["envdAccessToken"].as_str() {
            request = request.header("X-Access-Token", token)
        }
        Ok(request)
    }
    async fn events(&self, mut response: reqwest::Response, pid: &mut Option<i64>) -> Result<i64> {
        let mut decoder = Decoder::default();
        let mut exit = None;
        while let Some(chunk) = response.chunk().await? {
            let end = decoder.decode::<true, _>(&chunk, |frame| -> Result<()> {
                let Some(event) = serde_json::from_slice::<Message>(frame)?.event else {
                    return Ok(());
                };
                if let Some(start) = event.start {
                    *pid = number(&start["pid"])
                }
                if let Some(out) = event.end {
                    exit = Some(match out.get("exitCode").or_else(|| out.get("exit_code")) {
                        None => 0,
                        Some(code) => number(code).ok_or("invalid process exit")?,
                    });
                }
                Ok(())
            })?;
            if let Some(t) = end {
                if let Some(e) = t.get("error") {
                    return Err(e.to_string().into());
                }
                return exit.ok_or_else(|| "missing process exit".into());
            }
        }
        Err("guest stream disconnected".into())
    }
    pub async fn command(
        &self,
        sandbox: &Value,
        r: &ReplayOptions,
        cmd: &super::prepare::EncodedCommand,
        stop: &mut tokio::sync::watch::Receiver<bool>,
    ) -> Result<Option<i64>> {
        let request = self.process(sandbox, &self.start)?.body(cmd.0.clone());
        let mut pid = None;
        let wait = async {
            let response = self.checked(request.send().await?).await?;
            self.events(response, &mut pid).await
        };
        tokio::select! {
            result=wait=>return result.map(Some),
            _=tokio::time::sleep(Duration::try_from_secs_f64(r.command_timeout_sec)?),if r.command_timeout_sec>0.=>{},
            _=stop.wait_for(|v| *v)=>{}
        }
        if let Some(pid) = pid {
            let kill = self
                .process(sandbox, &self.signal)?
                .timeout(Duration::from_secs(r.request_timeout_sec))
                .json(&json!({"process":{"pid":pid},"signal":9}));
            self.checked(kill.send().await?).await?;
        }
        Ok(None)
    }
}
