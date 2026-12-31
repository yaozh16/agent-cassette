use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::common::helpers::error::{Error, Result};

#[derive(Deserialize, Serialize)]
struct ReadinessState {
    endpoints: Vec<String>,
}

pub fn publish_readiness(pid_file: &Path, endpoints: &[String]) -> Result<()> {
    if endpoints.is_empty() {
        return Err(Error::Invalid(
            "daemon readiness requires at least one endpoint".to_string(),
        ));
    }
    let path = readiness_path(pid_file);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(format!(".{}.tmp", uuid::Uuid::new_v4()));
    let temporary = PathBuf::from(temporary);
    let state = ReadinessState {
        endpoints: endpoints.to_vec(),
    };
    std::fs::write(&temporary, serde_json::to_vec(&state)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

pub fn clear_readiness(pid_file: &Path) -> Result<()> {
    match std::fs::remove_file(readiness_path(pid_file)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

pub(super) fn read_readiness(pid_file: &Path) -> Result<Option<Vec<String>>> {
    let bytes = match std::fs::read(readiness_path(pid_file)) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let state: ReadinessState = serde_json::from_slice(&bytes)?;
    Ok(Some(state.endpoints))
}

fn readiness_path(pid_file: &Path) -> PathBuf {
    let mut path = pid_file.as_os_str().to_os_string();
    path.push(".ready.json");
    PathBuf::from(path)
}
