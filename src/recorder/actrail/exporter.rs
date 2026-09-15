//! 把录制到的完整请求异步 POST 到 actrail-kv receiver。

use crate::common::contracts::protocol::LlmRequest;

use super::config::ActrailConfig;

/// 直推 payload 中承载上游 usage 的保留字段名（与 actrail-kv 分析器约定）。
pub const RESPONSE_USAGE_KEY: &str = "_actrail_response_usage";

/// 上游响应 usage 摘要：prompt/缓存命中/输出 token。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ResponseUsage {
    pub prompt_tokens: u32,
    pub cached_tokens: u32,
    pub completion_tokens: u32,
}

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

    pub fn export(
        &self,
        request_raw: Option<&LlmRequest>,
        session_id: &str,
        response_usage: Option<ResponseUsage>,
    ) {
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
        let body_value = match build_export_body(payload, response_usage.as_ref()) {
            Ok(value) => value,
            Err(error) => {
                tracing::warn!("actrail export serialize failed: {error}");
                return;
            }
        };
        let body = match serde_json::to_vec(&body_value) {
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

/// 构造直推 body：原始请求 JSON + 可选 `_actrail_response_usage` 保留字段。
fn build_export_body(
    payload: &LlmRequest,
    usage: Option<&ResponseUsage>,
) -> std::result::Result<serde_json::Value, serde_json::Error> {
    let mut body_value = serde_json::to_value(payload)?;
    if let (Some(usage), serde_json::Value::Object(object)) = (usage, &mut body_value) {
        object.insert(RESPONSE_USAGE_KEY.to_string(), serde_json::to_value(usage)?);
    }
    Ok(body_value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_body_appends_response_usage_without_losing_request_fields() {
        let request = LlmRequest {
            model: "GLM-5.3".to_string(),
            messages: Vec::new(),
            stream: true,
            ..LlmRequest::default()
        };
        let usage = ResponseUsage {
            prompt_tokens: 1000,
            cached_tokens: 768,
            completion_tokens: 42,
        };
        let body = build_export_body(&request, Some(&usage)).expect("body");
        assert_eq!(body["model"], "GLM-5.3");
        assert_eq!(body[RESPONSE_USAGE_KEY]["prompt_tokens"], 1000);
        assert_eq!(body[RESPONSE_USAGE_KEY]["cached_tokens"], 768);
        assert_eq!(body[RESPONSE_USAGE_KEY]["completion_tokens"], 42);
    }

    #[test]
    fn export_body_without_usage_is_unchanged_request() {
        let request = LlmRequest {
            model: "GLM-5.3".to_string(),
            ..LlmRequest::default()
        };
        let body = build_export_body(&request, None).expect("body");
        assert!(body.get(RESPONSE_USAGE_KEY).is_none());
    }
}
