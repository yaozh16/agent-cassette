use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use fs2::FileExt;

use crate::common::helpers::error::{Error, Result};

pub struct InstanceLock {
    _file: File,
}

pub(super) struct LaunchLock {
    _file: File,
}

pub fn acquire_instance_lock(pid_file: &Path) -> Result<InstanceLock> {
    let file = open_lock(&lock_path(pid_file, "instance"))?;
    file.try_lock_exclusive().map_err(|error| {
        if error.kind() == std::io::ErrorKind::WouldBlock {
            Error::Invalid("another daemon instance already holds the lifecycle lock".to_string())
        } else {
            error.into()
        }
    })?;
    write_pid(pid_file)?;
    Ok(InstanceLock { _file: file })
}

pub(super) fn acquire_launch_lock(pid_file: &Path) -> Result<LaunchLock> {
    let file = open_lock(&lock_path(pid_file, "launch"))?;
    file.try_lock_exclusive().map_err(|error| {
        if error.kind() == std::io::ErrorKind::WouldBlock {
            Error::Invalid("daemon startup is already in progress".to_string())
        } else {
            error.into()
        }
    })?;
    Ok(LaunchLock { _file: file })
}

pub(super) fn instance_locked(pid_file: &Path) -> Result<bool> {
    lock_is_held(&lock_path(pid_file, "instance"))
}

pub(super) fn launch_locked(pid_file: &Path) -> Result<bool> {
    lock_is_held(&lock_path(pid_file, "launch"))
}

fn lock_is_held(path: &Path) -> Result<bool> {
    let file = open_lock(path)?;
    match file.try_lock_exclusive() {
        Ok(()) => {
            FileExt::unlock(&file)?;
            Ok(false)
        }
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(true),
        Err(error) => Err(error.into()),
    }
}

fn open_lock(path: &Path) -> Result<File> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(path)?)
}

fn write_pid(pid_file: &Path) -> Result<()> {
    if let Some(parent) = pid_file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = File::create(pid_file)?;
    serde_json::to_writer(
        &file,
        &serde_json::json!({
            "format_version": 1,
            "pid": std::process::id(),
        }),
    )?;
    file.sync_all()?;
    Ok(())
}

fn lock_path(pid_file: &Path, kind: &str) -> PathBuf {
    let mut path = pid_file.as_os_str().to_os_string();
    path.push(format!(".{kind}.lock"));
    PathBuf::from(path)
}
