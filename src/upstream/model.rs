use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpstreamKind {
    OpenaiCompatible,
    Anthropic,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case", deny_unknown_fields)]
pub enum CredentialInput {
    Environment { name: String },
    Managed { value: String },
}

impl fmt::Debug for CredentialInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Environment { name } => formatter
                .debug_struct("Environment")
                .field("name", name)
                .finish(),
            Self::Managed { .. } => formatter.write_str("Managed([REDACTED])"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum CredentialView {
    Environment { name: String, available: bool },
    Managed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpstreamInput {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    pub kind: UpstreamKind,
    pub base_url: String,
    pub default_model: String,
    #[serde(default)]
    pub credential: Option<CredentialInput>,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    #[serde(default)]
    pub make_default: bool,
}

fn enabled_by_default() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpstreamRecord {
    pub id: String,
    pub name: Option<String>,
    pub kind: UpstreamKind,
    pub base_url: String,
    pub default_model: String,
    pub models: Vec<String>,
    pub credential: CredentialView,
    pub enabled: bool,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpstreamTestResult {
    pub upstream_id: String,
    pub models: Vec<String>,
    pub latency_ms: u128,
}

#[derive(Clone)]
pub struct ResolvedUpstream {
    pub id: String,
    pub kind: UpstreamKind,
    pub base_url: String,
    pub model: String,
    credential: Arc<str>,
}

impl ResolvedUpstream {
    pub(crate) fn new(
        id: String,
        kind: UpstreamKind,
        base_url: String,
        model: String,
        credential: String,
    ) -> Self {
        Self {
            id,
            kind,
            base_url,
            model,
            credential: Arc::from(credential),
        }
    }

    pub fn credential(&self) -> &str {
        &self.credential
    }
}

impl fmt::Debug for ResolvedUpstream {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ResolvedUpstream")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("credential", &"[REDACTED]")
            .finish()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct StoredUpstream {
    pub input: UpstreamInput,
    pub credential: CredentialInput,
    pub models: Vec<String>,
    pub is_default: bool,
}

impl StoredUpstream {
    pub(super) fn record(&self) -> UpstreamRecord {
        UpstreamRecord {
            id: self.input.id.clone(),
            name: self.input.name.clone(),
            kind: self.input.kind,
            base_url: self.input.base_url.clone(),
            default_model: self.input.default_model.clone(),
            models: self.models.clone(),
            credential: match &self.credential {
                CredentialInput::Environment { name } => CredentialView::Environment {
                    name: name.clone(),
                    available: std::env::var_os(name).is_some(),
                },
                CredentialInput::Managed { .. } => CredentialView::Managed,
            },
            enabled: self.input.enabled,
            is_default: self.is_default,
        }
    }
}
