//! Serve persistent HTTP/1.1 connections on Tokio worker threads.
use crate::{config::Config, process, sandbox};
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::body::Incoming;
use hyper::header::{HeaderValue, CONTENT_TYPE};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use std::io::{self, Write};
use std::sync::Arc;
use tokio::net::TcpListener;

struct Server {
    templates: Bytes,
    start: Bytes,
    sandboxes: sandbox::Sandboxes,
}

type Reply = Response<Full<Bytes>>;
type Error = Box<dyn std::error::Error + Send + Sync>;

fn reply(status: StatusCode, payload: Bytes) -> Reply {
    let mut response = Response::new(Full::new(payload));
    *response.status_mut() = status;
    response
        .headers_mut()
        .insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    response
}

impl Server {
    async fn handle(&self, request: Request<Incoming>) -> Result<Reply, Error> {
        let (parts, mut body) = request.into_parts();
        let path = parts.uri.path();
        if parts.method == Method::POST && path == "/sandboxes" {
            let payload = body.collect().await?.to_bytes();
            let created = self.sandboxes.create(serde_json::from_slice(&payload)?);
            return Ok(reply(StatusCode::CREATED, created));
        }

        // Drain every frame for connection reuse without assembling command bodies.
        while let Some(frame) = body.frame().await {
            frame?;
        }
        Ok(match (parts.method, path) {
            (Method::POST, "/process.Process/Start") => {
                let mut response = Response::new(Full::new(self.start.clone()));
                response.headers_mut().insert(
                    CONTENT_TYPE,
                    HeaderValue::from_static("application/connect+json"),
                );
                response
            }
            (Method::POST, "/process.Process/SendSignal") => reply(StatusCode::OK, "{}".into()),
            (Method::GET, "/templates") => reply(StatusCode::OK, self.templates.clone()),
            (Method::GET, "/v2/sandboxes") => reply(StatusCode::OK, self.sandboxes.list()),
            (method, path) => self.lifecycle(method, path),
        })
    }

    fn lifecycle(&self, method: Method, path: &str) -> Reply {
        let missing = || reply(StatusCode::NOT_FOUND, Bytes::new());
        let Some(target) = path.strip_prefix("/sandboxes/") else {
            return missing();
        };
        match (method, target.split_once('/')) {
            (Method::DELETE, None) => {
                self.sandboxes.delete(target);
                reply(StatusCode::NO_CONTENT, Bytes::new())
            }
            (Method::POST, Some((id, "pause"))) => self
                .sandboxes
                .pause(id)
                .map(|()| reply(StatusCode::NO_CONTENT, Bytes::new()))
                .unwrap_or_else(missing),
            (Method::POST, Some((id, "connect"))) => self
                .sandboxes
                .resume(id)
                .map(|data| reply(StatusCode::OK, data))
                .unwrap_or_else(missing),
            _ => missing(),
        }
    }
}

pub(crate) async fn serve(config: Config) -> io::Result<()> {
    let listener = TcpListener::bind((config.host.as_str(), config.port)).await?;
    let server = Arc::new(Server {
        templates: sandbox::templates(&config),
        start: process::start(),
        sandboxes: sandbox::Sandboxes::default(),
    });
    println!("ready");
    io::stdout().flush()?;
    loop {
        let (socket, _) = listener.accept().await?;
        socket.set_nodelay(true)?;
        let server = server.clone();
        tokio::spawn(async move {
            let api = service_fn(|req| server.handle(req));
            if let Err(error) = http1::Builder::new()
                .serve_connection(TokioIo::new(socket), api)
                .await
            {
                eprintln!("{error}");
            }
        });
    }
}
