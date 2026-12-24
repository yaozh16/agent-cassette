//! Bind template aliases and recover ambiguous sandbox creates by task metadata.
use super::super::{dataset::WorkloadProfile, runtime::Runtime, storage::Result};
use super::{ReplayOptions, Sandbox};
use reqwest::{Client, RequestBuilder, StatusCode};
use serde_json::{json, Value};
use std::{collections::BTreeMap, fs, path::Path, time::Duration};

pub(crate) struct AgentEnvClient {
    pub http: Client,
    pub start: reqwest::Request,
    pub signal: reqwest::Request,
    url: String,
    key: String,
    timeout: Duration,
}
impl AgentEnvClient {
    pub fn new(rt: &Runtime, replay: &ReplayOptions, key: Option<&Path>) -> Result<Self> {
        let http = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()?;
        let guest = rt.guest_url.clone().unwrap_or_else(|| rt.url());
        let process = |method: &str| {
            http.post(format!("{guest}/process.Process/{method}"))
                .basic_auth(&replay.user, Some(""))
                .header("Connect-Protocol-Version", "1")
                .header("E2b-Sandbox-Port", "49983")
        };
        Ok(Self {
            start: process("Start")
                .header("Content-Type", "application/connect+json")
                .build()?,
            signal: process("SendSignal").build()?,
            http,
            url: rt.url(),
            key: key
                .map(fs::read_to_string)
                .transpose()?
                .unwrap_or_default()
                .trim()
                .into(),
            timeout: Duration::from_secs(replay.request_timeout_sec),
        })
    }
    async fn send(&self, request: RequestBuilder) -> Result<reqwest::Response> {
        Ok(request
            .timeout(self.timeout)
            .header("X-API-Key", &self.key)
            .send()
            .await?)
    }
    pub async fn checked(&self, response: reqwest::Response) -> Result<reqwest::Response> {
        if response.status().is_success() {
            return Ok(response);
        }
        let code = response.status();
        let mut message = response.text().await?;
        if !self.key.is_empty() {
            message = message.replace(&self.key, "[redacted]")
        }
        Err(format!("{code}: {message}").into())
    }
    pub async fn templates(&self, sandbox: &Sandbox, p: &WorkloadProfile) -> Result<Vec<String>> {
        let response = self
            .send(self.http.get(format!("{}/templates", self.url)))
            .await?;
        let rows: Vec<Value> = self.checked(response).await?.json().await?;
        let mut names = BTreeMap::new();
        for row in &rows {
            for field in ["names", "aliases"] {
                for name in row[field]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .chain([&row["templateID"]])
                {
                    if let Some(key) = name.as_str() {
                        names.insert(key, row);
                    }
                }
            }
        }
        let resolve = |name: &str| -> Result<String> {
            let row = names
                .get(name)
                .ok_or_else(|| format!("template not found: {name}"))?;
            if row["buildStatus"] != "ready"
                || row["cpuCount"] != sandbox.cpus
                || row["memoryMB"] != (sandbox.memory_gib * 1024.) as u64
            {
                return Err(format!("template not ready or CPU/memory mismatch: {name}").into());
            }
            Ok(row["templateID"].as_str().ok_or("templateID")?.into())
        };
        p.entries
            .iter()
            .map(|e| resolve(&e.sandbox_template))
            .collect()
    }
    pub async fn cleanup(&self, job_id: u64, mut deleted: impl FnMut()) -> Result<()> {
        for sandbox in self
            .matching(&json!({"cassette_job":job_id.to_string()}))
            .await?
        {
            self.delete(&sandbox).await?;
            deleted();
        }
        Ok(())
    }
    pub async fn matching(&self, metadata: &Value) -> Result<Vec<String>> {
        let mut ids = vec![];
        let mut token = String::new();
        loop {
            let mut request = self
                .http
                .get(format!("{}/v2/sandboxes?limit=100", self.url));
            if !token.is_empty() {
                request = request.query(&[("nextToken", &token)])
            }
            let response = self.checked(self.send(request).await?).await?;
            token = response
                .headers()
                .get("X-Next-Token")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .into();
            for row in response.json::<Vec<Value>>().await? {
                if metadata
                    .as_object()
                    .unwrap()
                    .iter()
                    .all(|(key, value)| row["metadata"][key] == *value)
                {
                    ids.push(row["sandboxID"].as_str().ok_or("sandboxID")?.into())
                }
            }
            if token.is_empty() {
                return Ok(ids);
            }
        }
    }
    pub async fn create(
        &self,
        template: &str,
        metadata: &Value,
        r: &ReplayOptions,
    ) -> Result<Value> {
        let body = Self::create_body(template, metadata, r.sandbox_timeout_sec);
        let mut attempt = 0;
        loop {
            let result = async {
                let response = self
                    .send(
                        self.http
                            .post(format!("{}/sandboxes", self.url))
                            .json(&body),
                    )
                    .await?;
                Ok::<Value, Box<dyn std::error::Error + Send + Sync>>(
                    self.checked(response).await?.json().await?,
                )
            }
            .await;
            match result {
                Ok(value) => return Ok(value),
                Err(e) => {
                    let matches = self.matching(metadata).await?;
                    if let Some((first, duplicates)) = matches.split_first() {
                        for id in duplicates {
                            self.delete(id).await?
                        }
                        return self.resume(first, r).await;
                    }
                    if attempt >= r.create_retries {
                        return Err(e);
                    }
                    attempt += 1;
                }
            }
        }
    }
    pub async fn resume(&self, id: &str, r: &ReplayOptions) -> Result<Value> {
        let mut retries = r.resume_retries;
        loop {
            let req = self
                .http
                .post(format!("{}/sandboxes/{id}/connect", self.url))
                .json(&json!({"timeout":r.sandbox_timeout_sec}));
            let response = async { self.checked(self.send(req).await?).await }.await;
            match response {
                Ok(res) => return Ok(res.json().await?),
                Err(e) if retries == 0 => return Err(e),
                Err(_) => retries -= 1,
            }
        }
    }
    pub fn create_body(template: &str, metadata: &Value, timeout: u64) -> Value {
        json!({"templateID":template,"metadata":metadata,"secure":true,"allow_internet_access":true,
            "envVars":{},"timeout":timeout})
    }
    // Timed requests make exactly one attempt. Recovery belongs to cleanup.
    pub async fn launch_once(&self, id: Option<&str>, body: bytes::Bytes) -> Result<String> {
        #[derive(serde::Deserialize)]
        struct SandboxId {
            #[serde(rename = "sandboxID")]
            id: String,
        }
        let path = match id {
            Some(id) => format!("{}/sandboxes/{id}/connect", self.url),
            None => format!("{}/sandboxes", self.url),
        };
        let req = self
            .http
            .post(path)
            .header("Content-Type", "application/json")
            .body(body);
        let response = self.checked(self.send(req).await?).await?;
        if id.is_some() && response.status() != StatusCode::CREATED {
            return Err(format!("resume expected HTTP 201, got {}", response.status()).into());
        }
        let actual = response.json::<SandboxId>().await?.id;
        match id {
            Some(expected) if actual != expected => Err("resume sandboxID mismatch".into()),
            None if actual.is_empty() => Err("create returned an empty sandboxID".into()),
            _ => Ok(actual),
        }
    }
    pub async fn delete_once(&self, id: &str) -> Result<()> {
        let req = self.http.delete(format!("{}/sandboxes/{id}", self.url));
        self.checked(self.send(req).await?).await?.bytes().await?;
        Ok(())
    }
    pub async fn pause(&self, id: &str) -> Result<()> {
        let req = self
            .http
            .post(format!("{}/sandboxes/{id}/pause", self.url))
            .json(&json!({"memory":true}));
        self.checked(self.send(req).await?).await?;
        Ok(())
    }
    pub async fn delete(&self, id: &str) -> Result<()> {
        let response = self
            .send(self.http.delete(format!("{}/sandboxes/{id}", self.url)))
            .await?;
        if response.status() != StatusCode::NOT_FOUND {
            self.checked(response).await?;
        }
        Ok(())
    }
}
