use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use fs2::FileExt;

use crate::common::helpers::error::{Error, Result};

use super::record::AgentRecord;
use super::registration::AgentRegistration;

const FORMAT_VERSION: u32 = 1;

pub fn register_agent_endpoint(endpoint: &str) -> Result<AgentRegistration> {
    validate_endpoint(endpoint)?;
    let directory = registry_directory()?;
    let id = uuid::Uuid::new_v4().to_string();
    let record_path = directory.join(format!("{id}.json"));
    let lock_path = directory.join(format!("{id}.lock"));
    let lock = open_lock(&lock_path)?;
    lock.try_lock_exclusive()?;

    let record = AgentRecord {
        format_version: FORMAT_VERSION,
        endpoint: endpoint.trim_end_matches('/').to_string(),
    };
    write_record(&record_path, &record)?;
    Ok(AgentRegistration {
        _lock: lock,
        record_path,
        lock_path,
    })
}

pub fn discover_agent_endpoint() -> Result<String> {
    let directory = registry_directory()?;
    let mut endpoints = Vec::new();
    for entry in std::fs::read_dir(&directory)? {
        let entry = entry?;
        let record_path = entry.path();
        if record_path.extension().and_then(|value| value.to_str()) != Some("json") {
            continue;
        }
        let lock_path = record_path.with_extension("lock");
        let lock = open_lock(&lock_path)?;
        match lock.try_lock_exclusive() {
            Ok(()) => {
                FileExt::unlock(&lock)?;
                drop(lock);
                remove_stale_registration(&record_path, &lock_path)?;
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                let bytes = match std::fs::read(&record_path) {
                    Ok(bytes) => bytes,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(error.into()),
                };
                let record: AgentRecord = serde_json::from_slice(&bytes)?;
                if record.format_version != FORMAT_VERSION {
                    return Err(Error::Unsupported(format!(
                        "agent discovery record format {}",
                        record.format_version
                    )));
                }
                validate_endpoint(&record.endpoint)?;
                endpoints.push(record.endpoint);
            }
            Err(error) => return Err(error.into()),
        }
    }
    endpoints.sort();
    endpoints.dedup();
    match endpoints.as_slice() {
        [endpoint] => Ok(endpoint.clone()),
        [] => Err(Error::NotFound(
            "no running agent-cassette service was discovered".to_string(),
        )),
        _ => Err(Error::Invalid(format!(
            "multiple agent-cassette services were discovered: {}",
            endpoints.join(", ")
        ))),
    }
}

fn registry_directory() -> Result<PathBuf> {
    let root = runtime_root();
    std::fs::create_dir_all(&root)?;
    secure_runtime_root(&root)?;
    let directory = root.join("services");
    std::fs::create_dir_all(&directory)?;
    secure_runtime_root(&directory)?;
    Ok(directory)
}

fn runtime_root() -> PathBuf {
    if let Some(path) = std::env::var_os("XDG_RUNTIME_DIR") {
        let path = PathBuf::from(path);
        if path.is_absolute() {
            return path.join("agent-cassette");
        }
    }
    #[cfg(unix)]
    {
        return std::env::temp_dir().join(format!("agent-cassette-{}", unsafe { libc::geteuid() }));
    }
    #[cfg(not(unix))]
    std::env::temp_dir().join("agent-cassette")
}

#[cfg(unix)]
fn secure_runtime_root(path: &Path) -> Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    let metadata = std::fs::symlink_metadata(path)?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err(Error::Invalid(format!(
            "service discovery path is not a directory: {}",
            path.display()
        )));
    }
    if metadata.uid() != unsafe { libc::geteuid() } {
        return Err(Error::Invalid(format!(
            "service discovery path is not owned by the current user: {}",
            path.display()
        )));
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

#[cfg(not(unix))]
fn secure_runtime_root(_path: &Path) -> Result<()> {
    Ok(())
}

fn open_lock(path: &Path) -> Result<File> {
    Ok(OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(path)?)
}

fn write_record(path: &Path, record: &AgentRecord) -> Result<()> {
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    std::fs::write(&temporary, serde_json::to_vec(record)?)?;
    std::fs::rename(temporary, path)?;
    Ok(())
}

fn remove_stale_registration(record_path: &Path, lock_path: &Path) -> Result<()> {
    remove_if_exists(record_path)?;
    remove_if_exists(lock_path)
}

fn remove_if_exists(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn validate_endpoint(endpoint: &str) -> Result<()> {
    let endpoint = endpoint.trim_end_matches('/');
    let valid_scheme = endpoint.starts_with("http://") || endpoint.starts_with("https://");
    if !valid_scheme
        || endpoint
            .split_once("://")
            .is_none_or(|(_, rest)| rest.is_empty())
    {
        return Err(Error::Invalid(format!(
            "invalid agent-cassette discovery endpoint: {endpoint}"
        )));
    }
    Ok(())
}
