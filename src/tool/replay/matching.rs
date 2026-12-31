use super::super::contracts::Request;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::Value;

pub(super) fn matches(recorded: &Request, incoming: &Request) -> bool {
    if recorded.method != incoming.method
        || recorded.user != incoming.user
        || recorded.path != incoming.path
    {
        return false;
    }
    let semantic_headers = |request: &Request| {
        request
            .headers
            .iter()
            .filter(|(name, _)| {
                !matches!(name.as_str(), "accept-encoding" | "accept" | "content-type")
            })
            .map(|(name, value)| (name.clone(), value.clone()))
            .collect::<Vec<_>>()
    };
    if semantic_headers(recorded) != semantic_headers(incoming) {
        return false;
    }
    let content_type = |request: &Request| {
        request
            .headers
            .get("content-type")
            .cloned()
            .unwrap_or_default()
    };
    let left = content_type(recorded);
    let right = content_type(incoming);
    if left == right && recorded.body == incoming.body {
        return true;
    }
    let media = |s: &str| {
        s.split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
    };
    let kind = media(&left);
    if kind != media(&right) {
        return false;
    }
    let (Ok(a), Ok(b)) = (
        STANDARD.decode(&recorded.body),
        STANDARD.decode(&incoming.body),
    ) else {
        return false;
    };
    if kind == "application/json" {
        return matches!((serde_json::from_slice::<Value>(&a),serde_json::from_slice::<Value>(&b)),(Ok(a),Ok(b)) if a == b);
    }
    if kind == "multipart/form-data" {
        return matches!((parts(&a,&left),parts(&b,&right)),(Some(a),Some(b)) if a == b);
    }
    false
}

// MIME boundaries are transport-generated. Compare the contents between delimiter lines.
fn parts<'a>(body: &'a [u8], content_type: &str) -> Option<Vec<&'a [u8]>> {
    let boundary = content_type
        .split(';')
        .filter_map(|p| p.trim().split_once('='))
        .find(|(name, _)| name.eq_ignore_ascii_case("boundary"))?
        .1
        .trim_matches('"');
    let delimiter = format!("--{boundary}");
    let mut result = Vec::new();
    let mut offset = 0;
    let mut start = None;
    for line in body.split_inclusive(|&byte| byte == b'\n') {
        let trimmed = line.strip_suffix(b"\r\n").unwrap_or(line);
        if let Some(suffix) = trimmed.strip_prefix(delimiter.as_bytes()) {
            if suffix.is_empty() || suffix == b"--" {
                if let Some(i) = start {
                    result.push(&body[i..offset]);
                }
                if suffix == b"--" {
                    return start.map(|_| result);
                }
                start = Some(offset + line.len());
            }
        }
        offset += line.len();
    }
    None
}
