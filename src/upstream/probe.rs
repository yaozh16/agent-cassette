use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT, AUTHORIZATION};

use crate::common::helpers::error::{Error, Result};

use super::model::{UpstreamKind, UpstreamTestResult};

pub(super) struct UpstreamProbe {
    client: reqwest::Client,
}

impl UpstreamProbe {
    pub(super) fn new() -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|error| Error::Internal(format!("build upstream probe: {error}")))?;
        Ok(Self { client })
    }

    pub(super) async fn discover_models(
        &self,
        upstream_id: &str,
        kind: UpstreamKind,
        base_url: &str,
        credential: &str,
    ) -> Result<UpstreamTestResult> {
        let url = models_url(kind, base_url);
        let started = Instant::now();
        let request = match kind {
            UpstreamKind::OpenaiCompatible => self
                .client
                .get(&url)
                .header(AUTHORIZATION, format!("Bearer {credential}")),
            UpstreamKind::Anthropic => self
                .client
                .get(&url)
                .header("x-api-key", credential)
                .header("anthropic-version", "2023-06-01"),
        }
        .header(ACCEPT, "application/json");
        let response = request.send().await.map_err(|error| {
            Error::Provider(format!(
                "upstream {upstream_id} model discovery failed: {error}"
            ))
        })?;
        let status = response.status();
        let body = response.text().await.map_err(|error| {
            Error::Provider(format!(
                "upstream {upstream_id} model response failed: {error}"
            ))
        })?;
        if !status.is_success() {
            return Err(Error::Provider(format!(
                "upstream {upstream_id} rejected model discovery ({status}): {}",
                response_excerpt(&body)
            )));
        }
        let value: serde_json::Value = serde_json::from_str(&body).map_err(|error| {
            Error::Provider(format!(
                "upstream {upstream_id} returned an invalid model catalog: {error}"
            ))
        })?;
        let mut models = value
            .get("data")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|item| item.get("id").and_then(serde_json::Value::as_str))
            .map(str::to_owned)
            .collect::<Vec<_>>();
        models.sort();
        models.dedup();
        if models.is_empty() {
            return Err(Error::Provider(format!(
                "upstream {upstream_id} returned an empty model catalog"
            )));
        }
        Ok(UpstreamTestResult {
            upstream_id: upstream_id.to_owned(),
            models,
            latency_ms: started.elapsed().as_millis(),
        })
    }
}

fn models_url(kind: UpstreamKind, base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    match kind {
        UpstreamKind::OpenaiCompatible => format!("{base}/models"),
        UpstreamKind::Anthropic if base.ends_with("/v1") => format!("{base}/models"),
        UpstreamKind::Anthropic => format!("{base}/v1/models"),
    }
}

fn response_excerpt(body: &str) -> String {
    const LIMIT: usize = 512;
    let mut chars = body.chars();
    let excerpt = chars.by_ref().take(LIMIT).collect::<String>();
    if chars.next().is_some() {
        format!("{excerpt}…")
    } else {
        excerpt
    }
}
