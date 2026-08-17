//! 通用标识符校验（防止路径穿越等）。

use super::error::{Error, Result};

/// 剧本 / session / 服务组 id 白名单：ASCII 字母数字、点、下划线、连字符，长度 1..=128。
pub fn validate_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 128 {
        return Err(Error::Invalid("id must be 1..=128 chars".to_string()));
    }
    if !id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    {
        return Err(Error::Invalid(format!("invalid id: {id:?}")));
    }
    Ok(())
}
