//! 把录制到的完整请求异步 POST 到 actrail-kv receiver。

use crate::common::contracts::protocol::LlmRequest;

use super::config::ActrailConfig;

/// 每个录制请求触发一次直推；失败只记录日志，不影响录制主流程。
#[derive(Debug, Clone)]
pub struct ActrailExporter {
    config: ActrailConfig,
    client: reqwest::Client,
}

impl ActrailExporter {
    pub fn new(config: ActrailConfig) -> Self {
        Self {
            config,
            client: reqwest::Client::new(),
        }
    }

    pub fn export(&self, request_raw: Option<&LlmRequest>, session_id: &str) {
        if !self.config.enabled {
            return;
        }
        let Some(payload) = request_raw else {
            tracing::warn!("actrail export skipped: request_raw missing");
            return;
        };
        let client = self.client.clone();
        let url = self.config.receiver_url.clone();
        let endpoint_key = self.config.endpoint_key.clone();
        let agent_key = self.config.agent_key.clone();
        let model_deployment_key = self.config.model_deployment_key.clone();
        let session_header = (self.config.session_source == "recorder"
            && !session_id.trim().is_empty())
        .then(|| session_id.to_owned());
        let source = self.config.source.clone();
        let body = match serde_json::to_vec(payload) {
            Ok(body) => body,
            Err(error) => {
                tracing::warn!("actrail export serialize failed: {error}");
                return;
            }
        };
        tokio::spawn(async move {
            let mut request = client
                .post(format!("{}/requests", url.trim_end_matches('/')))
                .header("content-type", "application/json")
                .header("x-actrail-endpoint-key", endpoint_key)
                .header("x-actrail-source", source);
            if let Some(agent) = agent_key {
                request = request.header("x-actrail-agent-key", agent);
            }
            if let Some(model) = model_deployment_key {
                request = request.header("x-actrail-model-deployment-key", model);
            }
            if let Some(session) = session_header {
                request = request.header("x-actrail-session-key", session);
            }
            match request.body(body).send().await {
                Ok(response) => {
                    let status = response.status();
                    if !status.is_success() {
                        tracing::warn!("actrail export rejected with status {status}");
                    }
                }
                Err(error) => tracing::warn!("actrail export failed: {error}"),
            }
        });
    }
}
