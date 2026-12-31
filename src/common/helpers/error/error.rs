use std::io;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    ConfigFile(#[from] toml_config_fill::ConfigError),
    #[error("io: {0}")]
    Io(#[from] io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error(
        "configuration `{path}` is invalid\n  expected: {expected}\n  example: {example}\n  actual: {actual}"
    )]
    Configuration {
        path: String,
        expected: String,
        example: String,
        actual: String,
    },
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid: {0}")]
    Invalid(String),
    #[error("conflict: {0}")]
    Conflict(String),
    #[error("precondition failed: {0}")]
    Precondition(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("provider: {0}")]
    Provider(String),
    #[error("internal: {0}")]
    Internal(String),
}

impl Error {
    pub fn configuration(
        path: impl Into<String>,
        expected: impl Into<String>,
        example: impl Into<String>,
        actual: impl Into<String>,
    ) -> Self {
        Self::Configuration {
            path: path.into(),
            expected: expected.into(),
            example: example.into(),
            actual: actual.into(),
        }
    }

    pub fn within_configuration(self, parent: &str) -> Self {
        match self {
            Self::Configuration {
                path,
                expected,
                example,
                actual,
            } => {
                let path = if path == "<root>" {
                    parent.to_string()
                } else {
                    format!("{parent}.{path}")
                };
                Self::Configuration {
                    path,
                    expected,
                    example,
                    actual,
                }
            }
            error => error,
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
