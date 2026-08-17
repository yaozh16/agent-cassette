use tokio::net::TcpListener;

use crate::common::helpers::error::Result;

pub async fn bind(addr: &str) -> Result<TcpListener> {
    Ok(TcpListener::bind(addr).await?)
}
