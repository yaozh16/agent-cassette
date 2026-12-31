use std::fs::File;
use std::path::PathBuf;

pub struct AgentRegistration {
    pub(super) _lock: File,
    pub(super) record_path: PathBuf,
    pub(super) lock_path: PathBuf,
}

impl Drop for AgentRegistration {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.record_path);
        let _ = std::fs::remove_file(&self.lock_path);
    }
}
