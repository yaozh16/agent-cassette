use sha2::{Digest, Sha256};

/// 请求指纹：`sha256(method | path | query | sha256(body))`。
/// - 精确匹配：body 逐字节参与（内层哈希避免超长 body 直接拼料）
/// - body 归一化 / 前缀匹配延后（3c），当前接口收 `&[u8]` 便于后续替换归一化实现
pub fn compute(method: &str, path: &str, query: &str, body: &[u8]) -> String {
    let body_hash = hex(&Sha256::digest(body));
    let material = format!("{method}\n{path}\n{query}\n{body_hash}");
    hex(&Sha256::digest(material.as_bytes()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_and_body_sensitive() {
        let a = compute("GET", "/v1/foo", "a=1", b"");
        let b = compute("GET", "/v1/foo", "a=1", b"");
        let c = compute("GET", "/v1/foo", "a=1", b"x");
        let d = compute("POST", "/v1/foo", "a=1", b"");
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);
    }
}
