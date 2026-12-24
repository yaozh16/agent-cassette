//! Persist job metadata and keep large reports and samples in per-job directories.
use super::Result;
use redb::{Database, ReadableDatabase, ReadableTable, ReadableTableMetadata, TableDefinition};
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::{
    fs, io,
    ops::Bound::{Excluded, Unbounded},
    path::{Path, PathBuf},
};

const SEQUENCE: TableDefinition<&str, u64> = TableDefinition::new("sequence");
const STATUS: TableDefinition<u64, &[u8]> = TableDefinition::new("status");
const PENDING: TableDefinition<u64, &[u8]> = TableDefinition::new("pending");
const RUNTIME: TableDefinition<u64, &[u8]> = TableDefinition::new("runtime");
const FINISHED: TableDefinition<u64, u64> = TableDefinition::new("finished");

pub(crate) enum Cleanup {
    Job(u64),
    History {
        before: Option<u64>,
        keep: Option<u64>,
    },
}

pub(crate) struct JobStore {
    db: Database,
    results: PathBuf,
}

impl JobStore {
    pub fn open(root: &Path) -> Result<Self> {
        let db = Database::create(root.join("jobs.redb"))?;
        let tx = db.begin_write()?;
        tx.open_table(SEQUENCE)?;
        tx.open_table(STATUS)?;
        tx.open_table(PENDING)?;
        tx.open_table(RUNTIME)?;
        tx.open_table(FINISHED)?;
        tx.commit()?;
        Ok(Self {
            db,
            results: root.join("results"),
        })
    }

    pub fn directory(&self, id: u64) -> PathBuf {
        self.results.join(id.to_string())
    }

    pub fn next_id(&self) -> Result<u64> {
        let tx = self.db.begin_read()?;
        let sequence = tx.open_table(SEQUENCE)?;
        Ok(sequence.get("next")?.map_or(1, |value| value.value()))
    }

    pub fn submit(&self, id: u64, input: &impl Serialize, status: Value) -> Result<()> {
        let dir = self.directory(id);
        fs::create_dir_all(dir.join("tasks"))?;
        fs::create_dir_all(dir.join("observation"))?;
        // Deleting history must never cause an ID to be issued again.
        let tx = self.db.begin_write()?;
        tx.open_table(SEQUENCE)?.insert("next", id + 1)?;
        tx.open_table(PENDING)?
            .insert(id, serde_json::to_vec(input)?.as_slice())?;
        tx.open_table(STATUS)?
            .insert(id, serde_json::to_vec(&status)?.as_slice())?;
        tx.commit()?;
        Ok(())
    }

    pub fn pending(&self) -> Result<Vec<u64>> {
        let tx = self.db.begin_read()?;
        let pending = tx.open_table(PENDING)?;
        let mut ids = Vec::new();
        for item in pending.iter()? {
            ids.push(item?.0.value());
        }
        Ok(ids)
    }

    pub fn input<T: DeserializeOwned>(&self, id: u64) -> Result<T> {
        let tx = self.db.begin_read()?;
        let input = tx.open_table(PENDING)?.get(id)?.ok_or("job not pending")?;
        Ok(serde_json::from_slice(input.value())?)
    }

    pub fn status(&self, id: u64) -> Result<Value> {
        let tx = self.db.begin_read()?;
        let data = tx.open_table(STATUS)?.get(id)?.ok_or("job not found")?;
        Ok(serde_json::from_slice(data.value())?)
    }

    pub fn page(&self, after: u64, limit: usize) -> Result<Vec<Value>> {
        let tx = self.db.begin_read()?;
        let table = tx.open_table(STATUS)?;
        let mut rows = Vec::new();
        for item in table.range((Excluded(after), Unbounded))?.take(limit) {
            rows.push(serde_json::from_slice(item?.1.value())?);
        }
        Ok(rows)
    }

    pub fn update(&self, id: u64, status: Value) -> Result<()> {
        let tx = self.db.begin_write()?;
        tx.open_table(STATUS)?
            .insert(id, serde_json::to_vec(&status)?.as_slice())?;
        tx.commit()?;
        Ok(())
    }

    pub fn runtime(&self, id: u64) -> Result<Option<Value>> {
        let tx = self.db.begin_read()?;
        let data = tx.open_table(RUNTIME)?.get(id)?;
        Ok(data
            .map(|v| serde_json::from_slice(v.value()))
            .transpose()?)
    }

    pub fn save_runtime(&self, id: u64, data: Value) -> Result<()> {
        let tx = self.db.begin_write()?;
        tx.open_table(RUNTIME)?
            .insert(id, serde_json::to_vec(&data)?.as_slice())?;
        tx.commit()?;
        Ok(())
    }

    pub fn finish(&self, id: u64, status: Value, finished_at: u64) -> Result<()> {
        // Only a final status committed after the report is eligible for deletion.
        let tx = self.db.begin_write()?;
        tx.open_table(STATUS)?
            .insert(id, serde_json::to_vec(&status)?.as_slice())?;
        tx.open_table(PENDING)?.remove(id)?;
        tx.open_table(RUNTIME)?.remove(id)?;
        tx.open_table(FINISHED)?.insert(id, finished_at)?;
        tx.commit()?;
        Ok(())
    }

    fn candidates(&self, selection: Cleanup) -> Result<Vec<u64>> {
        let tx = self.db.begin_read()?;
        let finished = tx.open_table(FINISHED)?;
        match selection {
            Cleanup::Job(id) => {
                finished.get(id)?.ok_or("no finished job with this ID")?;
                Ok(vec![id])
            }
            Cleanup::History {
                before: None,
                keep: None,
            } => Ok(Vec::new()),
            Cleanup::History { before, keep } => {
                let eligible = finished.len()?.saturating_sub(keep.unwrap_or(0));
                let mut ids = Vec::new();
                for item in finished.iter()?.take(eligible as usize) {
                    let (id, ended) = item?;
                    if before.is_none_or(|cutoff| ended.value() < cutoff) {
                        ids.push(id.value());
                    }
                }
                Ok(ids)
            }
        }
    }

    pub fn delete(&self, selection: Cleanup) -> Result<usize> {
        let ids = self.candidates(selection)?;
        let mut deleted = 0;
        // Do file I/O outside the write transaction. A retry can finish an interrupted removal.
        for batch in ids.chunks(128) {
            for &id in batch {
                match fs::remove_dir_all(self.directory(id)) {
                    Ok(()) => (),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                    Err(e) => return Err(e.into()),
                }
            }
            let tx = self.db.begin_write()?;
            {
                let mut finished = tx.open_table(FINISHED)?;
                let mut status = tx.open_table(STATUS)?;
                for &id in batch {
                    finished.remove(id)?;
                    deleted += usize::from(status.remove(id)?.is_some());
                }
            }
            tx.commit()?;
        }
        Ok(deleted)
    }
}
