use std::fs::File;
use std::future::Future;
use std::io::BufReader;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

use axum::Router;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder as HyperBuilder;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tower::ServiceExt;

use crate::common::helpers::error::{Error, Result};

/// HTTPS 监听（TLS 终止）：rustls accept 循环，逐连接握手后经 hyper-util 交给 axum。
pub async fn serve_tls(listener: TcpListener, app: Router, acceptor: TlsAcceptor) -> Result<()> {
    let app = Arc::new(app);

    loop {
        let (stream, peer) = listener.accept().await?;
        let _ = stream.set_nodelay(true);
        let acceptor = acceptor.clone();
        let app = Arc::clone(&app);
        tokio::spawn(async move {
            let tls_stream = match acceptor.accept(stream).await {
                Ok(t) => t,
                Err(e) => {
                    tracing::warn!("tls handshake failed from {peer}: {e}");
                    return;
                }
            };
            let io = TokioIo::new(tls_stream);
            let service = RouterService(app);
            let builder = HyperBuilder::new(TokioExecutor::new());
            if let Err(e) = builder.serve_connection(io, service).await {
                tracing::warn!("tls connection error: {e}");
            }
        });
    }
}

pub(in crate::gateway) fn load_acceptor(cert_path: &Path, key_path: &Path) -> Result<TlsAcceptor> {
    let certs: Vec<rustls::pki_types::CertificateDer<'static>> =
        rustls_pemfile::certs(&mut BufReader::new(File::open(cert_path)?))
            .collect::<std::result::Result<Vec<_>, _>>()?;
    let key = rustls_pemfile::private_key(&mut BufReader::new(File::open(key_path)?))?
        .ok_or_else(|| Error::Invalid(format!("no private key in {}", key_path.display())))?;
    let config = rustls::ServerConfig::builder()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .map_err(|e| Error::Internal(format!("tls config: {e}")))?;
    Ok(TlsAcceptor::from(Arc::new(config)))
}

struct RouterService(Arc<Router>);

impl hyper::service::Service<hyper::Request<hyper::body::Incoming>> for RouterService {
    type Response = axum::response::Response;
    type Error = std::convert::Infallible;
    type Future =
        Pin<Box<dyn Future<Output = std::result::Result<Self::Response, Self::Error>> + Send>>;

    fn call(&self, req: hyper::Request<hyper::body::Incoming>) -> Self::Future {
        let router = Arc::clone(&self.0);
        Box::pin(async move {
            let (parts, body) = req.into_parts();
            let req = hyper::Request::from_parts(parts, axum::body::Body::new(body));
            let router = (*router).clone();
            Ok(router.oneshot(req).await.unwrap())
        })
    }
}
