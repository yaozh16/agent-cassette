//! 调用完成后原子发布，只有整个会话成功封存才允许读取。
use super::{Call, Manifest};
use crate::common::helpers::error::{Error, Result};
use std::{path::PathBuf, sync::Arc};
use uuid::Uuid;
pub(crate) type Store = Arc<dyn TraceStore>;

#[async_trait::async_trait]
pub(crate) trait TraceStore: Send + Sync {
    async fn begin(&self, id: Uuid) -> Result<()>;
    async fn append(&self, id: Uuid, call: &Call) -> Result<()>;
    async fn seal(&self, manifest: Manifest) -> Result<()>;
    async fn metadata(&self, id: Uuid) -> Result<Manifest>;
    async fn open(&self, id: Uuid) -> Result<Vec<Arc<Call>>>;
}
struct Files(PathBuf);
pub(crate) fn file_store(root: PathBuf) -> Store {
    Arc::new(Files(root))
}

#[async_trait::async_trait]
impl TraceStore for Files {
    async fn begin(&self, id: Uuid) -> Result<()> {
        tokio::fs::create_dir_all(&self.0).await?;
        tokio::fs::create_dir(self.0.join(id.to_string())).await?;
        Ok(())
    }
    async fn append(&self, id: Uuid, call: &Call) -> Result<()> {
        let dir = self.0.join(id.to_string());
        let tmp = dir.join(format!("{}.part", call.sequence));
        tokio::fs::write(&tmp, serde_json::to_vec(call)?).await?;
        tokio::fs::rename(tmp, dir.join(format!("{}.json", call.sequence))).await?;
        Ok(())
    }
    async fn seal(&self, manifest: Manifest) -> Result<()> {
        let dir = self.0.join(manifest.id.to_string());
        let tmp = dir.join("manifest.part");
        tokio::fs::write(&tmp, serde_json::to_vec(&manifest)?).await?;
        tokio::fs::rename(tmp, dir.join("manifest")).await?;
        Ok(())
    }
    async fn metadata(&self, id: Uuid) -> Result<Manifest> {
        let bytes = tokio::fs::read(self.0.join(id.to_string()).join("manifest"))
            .await
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    Error::NotFound("sealed tool trace".into())
                } else {
                    e.into()
                }
            })?;
        Ok(serde_json::from_slice(&bytes)?)
    }
    async fn open(&self, id: Uuid) -> Result<Vec<Arc<Call>>> {
        let manifest = self.metadata(id).await?;
        if !manifest.complete {
            return Err(Error::Conflict("interrupted tool trace".into()));
        }
        let mut calls = Vec::new();
        for index in 0..manifest.calls {
            let bytes =
                tokio::fs::read(self.0.join(id.to_string()).join(format!("{index}.json"))).await?;
            calls.push(Arc::new(serde_json::from_slice(&bytes)?));
        }
        Ok(calls)
    }
}
