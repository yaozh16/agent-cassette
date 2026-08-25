use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::common::helpers::error::Result;

use super::model::StoredUpstream;

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredCatalog {
    #[serde(default)]
    pub entries: Vec<StoredUpstream>,
}

pub(super) struct UpstreamStorage {
    path: PathBuf,
}

impl UpstreamStorage {
    pub(super) fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub(super) fn exists(&self) -> bool {
        self.path.exists()
    }

    pub(super) fn load(&self) -> Result<StoredCatalog> {
        if !self.exists() {
            return Ok(StoredCatalog::default());
        }
        let content = fs::read_to_string(&self.path)?;
        Ok(serde_json::from_str(&content)?)
    }

    pub(super) fn save(&self, catalog: &StoredCatalog) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = self.path.with_extension("json.tmp");
        write_private(&temporary, serde_json::to_vec_pretty(catalog)?)?;
        fs::rename(temporary, &self.path)?;
        Ok(())
    }
}

fn write_private(path: &Path, content: Vec<u8>) -> Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;

        let mut file = fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .mode(0o600)
            .open(path)?;
        std::io::Write::write_all(&mut file, &content)?;
    }
    #[cfg(not(unix))]
    fs::write(path, content)?;
    Ok(())
}
