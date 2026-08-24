use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::common::contracts::hook::{
    HookOperation, HookPlan, HookPlanDraft, ScheduledHookOperation,
};
use crate::common::helpers::error::{Error, Result};

use super::{ScheduledHookStore, ScheduledHookStoreConfig};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ScheduleState {
    #[serde(default)]
    screenplays: BTreeMap<String, ScreenplaySchedule>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct ScreenplaySchedule {
    #[serde(default)]
    current_step: u64,
    #[serde(default)]
    entries: Vec<ScheduledHookOperation>,
}

pub(super) struct FileScheduledHookStore {
    path: std::path::PathBuf,
    state: Mutex<ScheduleState>,
}

impl FileScheduledHookStore {
    pub fn open(config: &ScheduledHookStoreConfig) -> Result<Arc<dyn ScheduledHookStore>> {
        if config.path.as_os_str().is_empty() {
            return Err(Error::Invalid(
                "recorder.hook.store.path must not be empty".to_string(),
            ));
        }
        let state = match fs::read(&config.path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => ScheduleState::default(),
            Err(error) => return Err(error.into()),
        };
        Ok(Arc::new(Self {
            path: config.path.clone(),
            state: Mutex::new(state),
        }))
    }

    fn save(&self, state: &ScheduleState) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temporary = self
            .path
            .with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        fs::write(&temporary, serde_json::to_vec_pretty(state)?)?;
        fs::rename(temporary, &self.path)?;
        Ok(())
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, ScheduleState>> {
        self.state
            .lock()
            .map_err(|_| Error::Internal("hook schedule store lock poisoned".to_string()))
    }
}

impl ScheduledHookStore for FileScheduledHookStore {
    fn publish(&self, screenplay_id: &str, draft: HookPlanDraft) -> Result<HookPlan> {
        crate::common::helpers::validate_id(screenplay_id)?;
        let mut state = self.lock()?;
        let mut next_state = state.clone();
        let schedule = next_state
            .screenplays
            .entry(screenplay_id.to_string())
            .or_default();
        let mut targets = BTreeSet::new();
        let mut entries = Vec::with_capacity(draft.entries.len());
        for relative in draft.entries {
            if relative.next_n_steps == 0 {
                return Err(Error::Invalid(
                    "next_n_steps must be greater than zero".to_string(),
                ));
            }
            relative.operation.validate().map_err(Error::Invalid)?;
            let target_step = schedule
                .current_step
                .checked_add(relative.next_n_steps)
                .ok_or_else(|| Error::Invalid("target_step overflow".to_string()))?;
            if !targets.insert(target_step) {
                return Err(Error::Invalid(format!(
                    "hook plan contains duplicate target_step {target_step}"
                )));
            }
            entries.push(ScheduledHookOperation {
                target_step,
                operation: relative.operation,
            });
        }
        entries.sort_by_key(|entry| entry.target_step);
        schedule.entries = entries;
        let plan = HookPlan {
            screenplay_id: screenplay_id.to_string(),
            current_step: schedule.current_step,
            entries: schedule.entries.clone(),
        };
        self.save(&next_state)?;
        *state = next_state;
        Ok(plan)
    }

    fn get(&self, screenplay_id: &str) -> Result<HookPlan> {
        crate::common::helpers::validate_id(screenplay_id)?;
        let state = self.lock()?;
        let schedule = state.screenplays.get(screenplay_id);
        Ok(HookPlan {
            screenplay_id: screenplay_id.to_string(),
            current_step: schedule.map_or(0, |value| value.current_step),
            entries: schedule.map_or_else(Vec::new, |value| value.entries.clone()),
        })
    }

    fn clear(&self, screenplay_id: &str) -> Result<()> {
        crate::common::helpers::validate_id(screenplay_id)?;
        let mut state = self.lock()?;
        let mut next_state = state.clone();
        if let Some(schedule) = next_state.screenplays.get_mut(screenplay_id) {
            schedule.entries.clear();
        }
        self.save(&next_state)?;
        *state = next_state;
        Ok(())
    }

    fn advance_and_take(&self, screenplay_id: &str) -> Result<Option<HookOperation>> {
        crate::common::helpers::validate_id(screenplay_id)?;
        let mut state = self.lock()?;
        let mut next_state = state.clone();
        let schedule = next_state
            .screenplays
            .entry(screenplay_id.to_string())
            .or_default();
        schedule.current_step = schedule
            .current_step
            .checked_add(1)
            .ok_or_else(|| Error::Invalid("recording step overflow".to_string()))?;
        let operation = if schedule
            .entries
            .first()
            .is_some_and(|entry| entry.target_step == schedule.current_step)
        {
            Some(schedule.entries.remove(0).operation)
        } else {
            None
        };
        self.save(&next_state)?;
        *state = next_state;
        Ok(operation)
    }
}
