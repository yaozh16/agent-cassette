use std::path::{Path, PathBuf};

#[derive(Debug)]
pub struct OperationDirectory {
    root: PathBuf,
}

impl OperationDirectory {
    pub(super) fn new(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn resolve(&self, path: impl AsRef<Path>) -> PathBuf {
        let path = path.as_ref();
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.root.join(path)
        }
    }
}
