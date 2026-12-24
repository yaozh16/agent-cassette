use std::sync::Arc;

use async_trait::async_trait;
use tokio::sync::Mutex;

use crate::common::helpers::error::{Error, Result};
use crate::common::operation_directory::OperationDirectory;

use super::model::{
    CredentialInput, ResolvedUpstream, StoredUpstream, UpstreamInput, UpstreamRecord,
    UpstreamTestResult,
};
use super::probe::UpstreamProbe;
use super::storage::{StoredCatalog, UpstreamStorage};

#[async_trait]
pub trait UpstreamService: Send + Sync {
    async fn list(&self) -> Result<Vec<UpstreamRecord>>;
    async fn register(&self, input: UpstreamInput) -> Result<UpstreamRecord>;
    async fn replace(&self, id: &str, input: UpstreamInput) -> Result<UpstreamRecord>;
    async fn remove(&self, id: &str) -> Result<()>;
    async fn set_default(&self, id: &str) -> Result<UpstreamRecord>;
    async fn test(&self, id: &str) -> Result<UpstreamTestResult>;
    async fn resolve_model(&self, requested_model: Option<&str>) -> Result<ResolvedUpstream>;
}

pub async fn create_upstream_service(
    seed: Option<UpstreamInput>,
    directory: &OperationDirectory,
) -> Result<Arc<dyn UpstreamService>> {
    let storage = UpstreamStorage::new(directory.resolve("data/upstreams.json"));
    let has_catalog = storage.exists();
    let service = Arc::new(DefaultUpstreamService {
        state: Mutex::new(storage.load()?),
        storage,
        probe: UpstreamProbe::new()?,
    });
    if let Some(seed) = seed.filter(|_| !has_catalog) {
        service.register(seed).await?;
    }
    Ok(service)
}

struct DefaultUpstreamService {
    state: Mutex<StoredCatalog>,
    storage: UpstreamStorage,
    probe: UpstreamProbe,
}

#[async_trait]
impl UpstreamService for DefaultUpstreamService {
    async fn list(&self) -> Result<Vec<UpstreamRecord>> {
        let state = self.state.lock().await;
        Ok(state.entries.iter().map(StoredUpstream::record).collect())
    }

    async fn register(&self, mut input: UpstreamInput) -> Result<UpstreamRecord> {
        validate_input(&input)?;
        let credential = input
            .credential
            .take()
            .ok_or_else(|| Error::Invalid("credential is required for a new upstream".into()))?;
        let discovered = self.admit(&input, &credential).await?;
        let mut state = self.state.lock().await;
        if state.entries.iter().any(|entry| entry.input.id == input.id) {
            return Err(Error::Invalid(format!(
                "upstream {} already exists",
                input.id
            )));
        }
        if input.make_default {
            clear_default(&mut state);
        }
        let entry = StoredUpstream {
            is_default: input.make_default || (input.enabled && state.entries.is_empty()),
            input,
            credential,
            models: discovered.models,
        };
        let record = entry.record();
        state.entries.push(entry);
        self.storage.save(&state)?;
        Ok(record)
    }

    async fn replace(&self, id: &str, mut input: UpstreamInput) -> Result<UpstreamRecord> {
        if input.id != id {
            return Err(Error::Invalid("path id and payload id must match".into()));
        }
        validate_input(&input)?;
        let existing = {
            let state = self.state.lock().await;
            state
                .entries
                .iter()
                .find(|entry| entry.input.id == id)
                .cloned()
                .ok_or_else(|| Error::NotFound(format!("upstream {id}")))?
        };
        let credential = input
            .credential
            .take()
            .unwrap_or_else(|| existing.credential.clone());
        let discovered = self.admit(&input, &credential).await?;
        let mut state = self.state.lock().await;
        let index = state
            .entries
            .iter()
            .position(|entry| entry.input.id == id)
            .ok_or_else(|| Error::NotFound(format!("upstream {id}")))?;
        if input.make_default {
            clear_default(&mut state);
        }
        let remains_default = existing.is_default && input.enabled;
        let entry = StoredUpstream {
            is_default: input.make_default || remains_default,
            input,
            credential,
            models: discovered.models,
        };
        let record = entry.record();
        state.entries[index] = entry;
        if existing.is_default && !state.entries[index].is_default {
            if let Some(next) = state.entries.iter_mut().find(|entry| entry.input.enabled) {
                next.is_default = true;
            }
        }
        self.storage.save(&state)?;
        Ok(record)
    }

    async fn remove(&self, id: &str) -> Result<()> {
        let mut state = self.state.lock().await;
        let index = state
            .entries
            .iter()
            .position(|entry| entry.input.id == id)
            .ok_or_else(|| Error::NotFound(format!("upstream {id}")))?;
        let was_default = state.entries[index].is_default;
        state.entries.remove(index);
        if was_default {
            if let Some(next) = state.entries.iter_mut().find(|entry| entry.input.enabled) {
                next.is_default = true;
            }
        }
        self.storage.save(&state)
    }

    async fn set_default(&self, id: &str) -> Result<UpstreamRecord> {
        let mut state = self.state.lock().await;
        let index = state
            .entries
            .iter()
            .position(|entry| entry.input.id == id)
            .ok_or_else(|| Error::NotFound(format!("upstream {id}")))?;
        if !state.entries[index].input.enabled {
            return Err(Error::Invalid(format!("upstream {id} is disabled")));
        }
        clear_default(&mut state);
        state.entries[index].is_default = true;
        let record = state.entries[index].record();
        self.storage.save(&state)?;
        Ok(record)
    }

    async fn test(&self, id: &str) -> Result<UpstreamTestResult> {
        let entry = {
            let state = self.state.lock().await;
            state
                .entries
                .iter()
                .find(|entry| entry.input.id == id)
                .cloned()
                .ok_or_else(|| Error::NotFound(format!("upstream {id}")))?
        };
        let credential = resolve_credential(&entry.credential)?;
        self.probe
            .discover_models(id, entry.input.kind, &entry.input.base_url, &credential)
            .await
    }

    async fn resolve_model(&self, requested_model: Option<&str>) -> Result<ResolvedUpstream> {
        let state = self.state.lock().await;
        let selected = requested_model
            .filter(|model| !model.is_empty())
            .and_then(|model| unique_model(&state.entries, model))
            .or_else(|| {
                state
                    .entries
                    .iter()
                    .find(|entry| entry.is_default && entry.input.enabled)
                    .map(|entry| (entry, entry.input.default_model.as_str()))
            })
            .ok_or_else(|| Error::NotFound("no enabled upstream can serve the request".into()))?;
        let credential = resolve_credential(&selected.0.credential)?;
        Ok(ResolvedUpstream::new(
            selected.0.input.id.clone(),
            selected.0.input.kind,
            selected.0.input.base_url.clone(),
            selected.1.to_owned(),
            credential,
        ))
    }
}

impl DefaultUpstreamService {
    async fn admit(
        &self,
        input: &UpstreamInput,
        credential: &CredentialInput,
    ) -> Result<UpstreamTestResult> {
        let credential = resolve_credential(credential)?;
        let result = self
            .probe
            .discover_models(&input.id, input.kind, &input.base_url, &credential)
            .await?;
        if !result
            .models
            .iter()
            .any(|model| model == &input.default_model)
        {
            return Err(Error::Invalid(format!(
                "default model {} was not returned by upstream {}",
                input.default_model, input.id
            )));
        }
        Ok(result)
    }
}

fn validate_input(input: &UpstreamInput) -> Result<()> {
    crate::common::helpers::validate_id(&input.id)?;
    if input.default_model.trim().is_empty() {
        return Err(Error::Invalid("default_model must not be empty".into()));
    }
    if input.make_default && !input.enabled {
        return Err(Error::Invalid(
            "a disabled upstream cannot be made default".into(),
        ));
    }
    let url = reqwest::Url::parse(&input.base_url)
        .map_err(|error| Error::Invalid(format!("invalid upstream base_url: {error}")))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(Error::Invalid(
            "upstream base_url must be an absolute HTTP(S) URL".into(),
        ));
    }
    if !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(Error::Invalid(
            "upstream base_url must not contain credentials, query, or fragment".into(),
        ));
    }
    Ok(())
}

fn resolve_credential(input: &CredentialInput) -> Result<String> {
    let value = match input {
        CredentialInput::Environment { name } => std::env::var(name).map_err(|_| {
            Error::Invalid(format!("credential environment variable {name} is not set"))
        })?,
        CredentialInput::Managed { value } => value.clone(),
    };
    if value.trim().is_empty() {
        return Err(Error::Invalid(
            "upstream credential must not be empty".into(),
        ));
    }
    Ok(value)
}

fn unique_model<'a>(
    entries: &'a [StoredUpstream],
    requested: &'a str,
) -> Option<(&'a StoredUpstream, &'a str)> {
    if let Some((upstream_id, model)) = requested.split_once('/') {
        if let Some(entry) = entries.iter().find(|entry| {
            entry.input.enabled
                && entry.input.id == upstream_id
                && entry.models.iter().any(|candidate| candidate == model)
        }) {
            return Some((entry, model));
        }
    }
    let mut matches = entries.iter().filter(|entry| {
        entry.input.enabled && entry.models.iter().any(|candidate| candidate == requested)
    });
    let first = matches.next()?;
    matches.next().is_none().then_some((first, requested))
}

fn clear_default(state: &mut StoredCatalog) {
    for entry in &mut state.entries {
        entry.is_default = false;
    }
}
