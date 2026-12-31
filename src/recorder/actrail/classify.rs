//! 工具种类分类：AcTrail exec 摘要 → 稳定类型标签。

/// 从 exec 标签提取工具种类：取首 token 的 basename，小写归一，
/// 同族 shell 合并；无法识别时归 other。
pub fn classify_tool_type(label: &str) -> String {
    let first_token = label.split_whitespace().next().unwrap_or("");
    let basename = first_token.rsplit('/').next().unwrap_or("");
    let normalized = basename.trim().to_lowercase();
    match normalized.as_str() {
        "" => "other".to_string(),
        "sh" | "zsh" | "dash" | "ash" => "bash".to_string(),
        _ => normalized,
    }
}
