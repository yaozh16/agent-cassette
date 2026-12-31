use crate::common::contracts::protocol::LlmRequest;

/// 用于回放匹配的规范化请求表示（基于请求自身内容，Agent 零侵入）。
/// content_sig 经过日期归一化（跨日回放支持）：agent 框架注入的系统
/// 提示词日期被替换为 <DATE> 占位符，录制/回放不同日期不再导致首轮 miss。
/// 仅归一化已知前缀后的日期 token，不动工具输出中的时间戳（sequential 已容忍）。
#[derive(Debug, Clone, Default)]
pub struct NormalizedRequest {
    pub model: String,
    pub role_seq: Vec<String>,
    pub content_sig: String,
    pub has_tools: bool,
}

/// Agent 框架已知的日期注入前缀（方案 B 白名单）。
const DATE_PREFIXES: &[&str] = &[
    "Today's date: ",
    "Today's date:",
    "The current date is ",
    "Current date: ",
];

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
            content_sig: normalize_dates(content_sig),
            has_tools,
        }
    }
}

/// 将已知前缀后的日期 token 替换为 <DATE>。
/// 日期 token = 前缀后连续的字母/数字/空格/逗号/连字符（到首个其他字符截断）。
/// 长度约束 [5, 30] 避免误吞空串或过长内容。
fn normalize_dates(sig: String) -> String {
    let mut result = sig;
    for prefix in DATE_PREFIXES {
        let mut cursor = 0;
        while let Some(offset) = result[cursor..].find(prefix) {
            let date_start = cursor + offset + prefix.len();
            let date_end = result[date_start..]
                .find(|c: char| !(c.is_alphanumeric() || c == ' ' || c == ',' || c == '-'))
                .map(|i| date_start + i)
                .unwrap_or(result.len());
            let token_len = date_end.saturating_sub(date_start);
            if (5..=30).contains(&token_len) {
                result.replace_range(date_start..date_end, "<DATE>");
                cursor = date_start + "<DATE>".len();
            } else {
                cursor = date_start;
            }
        }
    }
    result
}
