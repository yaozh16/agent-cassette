//! 将沙箱 HTTP 请求和响应与录放契约相互转换。
use super::super::contracts::{Headers, Request, Response};
use crate::common::helpers::error::{Error, Result};
use axum::{
    body::{Body, Bytes},
    http::{HeaderMap, Method, Uri},
};
use base64::{engine::general_purpose::STANDARD, Engine};

pub(super) fn headers(raw: &HeaderMap) -> Headers {
    let mut selected: Headers = [
        "content-type",
        "content-encoding",
        "connect-protocol-version",
        "connect-content-encoding",
        "accept",
        "accept-encoding",
        "range",
        "content-range",
        "etag",
        "x-user",
    ]
    .into_iter()
    .filter_map(|key| Some((key.to_owned(), raw.get(key)?.to_str().ok()?.to_owned())))
    .collect();
    for (name, value) in raw
        .iter()
        .filter(|(name, _)| name.as_str().starts_with("x-metadata-"))
    {
        if let Ok(value) = value.to_str() {
            selected.insert(name.to_string(), value.to_owned());
        }
    }
    selected
}
pub(crate) fn request(method: Method, uri: &Uri, raw: &HeaderMap, body: Bytes) -> Result<Request> {
    let path = uri.path_and_query().map(|x| x.as_str()).unwrap_or("/");
    if reqwest::Url::parse(&format!("http://sandbox{path}"))
        .map_err(|_| Error::Invalid("invalid sandbox path".into()))?
        .query_pairs()
        .any(|(k, _)| {
            matches!(
                k.to_ascii_lowercase().as_str(),
                "signature" | "token" | "access_token" | "api_key"
            )
        })
    {
        return Err(Error::Invalid(
            "signed URLs cannot be recorded; use sandbox header authentication".into(),
        ));
    }
    // envd uses HTTP Basic to select a Unix account. Only the username belongs in a trace.
    let user = raw
        .get("authorization")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("basic"))
        .map(|(_, encoded)| {
            let bytes = STANDARD
                .decode(encoded)
                .map_err(|_| Error::Invalid("invalid Basic username".into()))?;
            std::str::from_utf8(&bytes)
                .ok()
                .and_then(|text| text.split_once(':'))
                .map(|(name, _)| name.to_owned())
                .ok_or_else(|| Error::Invalid("invalid Basic username".into()))
        })
        .transpose()?;
    Ok(Request {
        user,
        method: method.to_string(),
        path: path.to_string(),
        headers: headers(raw),
        body: STANDARD.encode(body),
    })
}
pub(crate) fn response(resp: Response) -> Result<axum::response::Response> {
    let mut builder = axum::http::Response::builder().status(resp.status);
    for (name, value) in resp.headers {
        builder = builder.header(name, value);
    }
    builder
        .body(Body::from_stream(resp.stream))
        .map_err(|e| Error::Internal(e.to_string()))
}
