use crate::common::contracts::protocol::LlmRequest;

/// 用于回放匹配的规范化请求表示（基于请求自身内容，Agent 零侵入）。
#[derive(Debug, Clone, Default)]
pub struct NormalizedRequest {
    pub model: String,
    pub role_seq: Vec<String>,
    pub content_sig: String,
    pub has_tools: bool,
}

impl From<&LlmRequest> for NormalizedRequest {
    fn from(req: &LlmRequest) -> Self {
        let mut role_seq = Vec::new();
        let mut content_sig = String::new();
        let mut has_tools = false;
        for msg in &req.messages {
            role_seq.push(msg.role.clone());
            if let Some(content) = &msg.content {
                content_sig.push_str(content);
            }
            if !msg.tool_calls.is_empty() {
                has_tools = true;
            }
        }
        if req.tools.is_some() {
            has_tools = true;
        }
        Self {
            model: req.model.clone(),
            role_seq,
            content_sig,
            has_tools,
        }
    }
}
