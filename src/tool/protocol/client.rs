//! 将调用发送至配置的沙箱，向上游注入本次运行的凭据。
use super::super::contracts::{Execution, Request, Response};
use super::{wire, Config};
use crate::common::helpers::error::{Error, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use futures::{StreamExt, TryStreamExt};
use std::sync::Arc;

struct Client {
    endpoint: reqwest::Url,
    http: reqwest::Client,
    token_env: Option<String>,
}
pub(crate) fn connect(cfg: &Config) -> Result<Vec<Arc<dyn Execution>>> {
    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| Error::Internal(e.to_string()))?;
    cfg.targets
        .iter()
        .map(|target| {
            let endpoint = reqwest::Url::parse(&target.sandbox_url)
                .map_err(|_| Error::Invalid("invalid tool sandbox URL".into()))?;
            if !matches!(endpoint.scheme(), "http" | "https")
                || endpoint.path() != "/"
                || endpoint.query().is_some()
                || endpoint.fragment().is_some()
                || !endpoint.username().is_empty()
                || endpoint.password().is_some()
            {
                return Err(Error::Invalid("expected sandbox HTTP(S) origin".into()));
            }
            Ok(Arc::new(Client {
                endpoint,
                http: http.clone(),
                token_env: target.token_env.clone(),
            }) as Arc<dyn Execution>)
        })
        .collect()
}
#[async_trait::async_trait]
impl Execution for Client {
    async fn execute(&self, req: &Request) -> Result<Response> {
        let mut url = self.endpoint.clone();
        let (path, query) = req
            .path
            .split_once('?')
            .map_or((req.path.as_str(), None), |(p, q)| (p, Some(q)));
        url.set_path(path);
        url.set_query(query);
        let method = req
            .method
            .parse()
            .map_err(|_| Error::Invalid("invalid method".into()))?;
        let mut builder = self.http.request(method, url);
        for (name, value) in &req.headers {
            builder = builder.header(name, value);
        }
        if let Some(user) = &req.user {
            builder = builder.basic_auth(user, Some(""));
        }
        if let Some(key) = &self.token_env {
            builder = builder.header(
                "X-Access-Token",
                std::env::var(key)
                    .map_err(|_| Error::Invalid("sandbox token unavailable".into()))?,
            );
        }
        let body = STANDARD
            .decode(&req.body)
            .map_err(|_| Error::Invalid("invalid trace payload".into()))?;
        let resp = builder
            .body(body)
            .send()
            .await
            .map_err(|e| Error::Provider(e.without_url().to_string()))?;
        Ok(Response {
            status: resp.status().as_u16(),
            headers: wire::headers(resp.headers()),
            stream: resp
                .bytes_stream()
                .map_err(|e| Error::Provider(e.without_url().to_string()))
                .boxed(),
        })
    }
}
