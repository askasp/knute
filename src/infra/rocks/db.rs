use rocksdb::{
    BoundColumnFamily, ColumnFamilyDescriptor, DBWithThreadMode, IteratorMode, MultiThreaded,
    Options, WriteBatch as RocksWriteBatch, WriteOptions,
};
use std::path::Path;
use std::sync::Arc;
use thiserror::Error;

// Column family names
pub const CF_EVENTS: &str = "events";
pub const CF_RM: &str = "rm";
pub const CF_IDX: &str = "idx";
pub const CF_TASKS: &str = "tasks";
pub const CF_LEASES: &str = "leases";
pub const CF_CKPT: &str = "ckpt";

#[derive(Error, Debug)]
pub enum DbError {
    #[error("RocksDB error: {0}")]
    Rocks(#[from] rocksdb::Error),
    #[error("Column family not found: {0}")]
    CfNotFound(String),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Key not found: {0}")]
    NotFound(String),
    #[error("Concurrency conflict: {0}")]
    Conflict(String),
    #[error("Invalid operation: {0}")]
    InvalidOperation(String),
}

pub type DbResult<T> = Result<T, DbError>;

pub struct RocksDb {
    db: DBWithThreadMode<MultiThreaded>,
}

impl RocksDb {
    pub fn open<P: AsRef<Path>>(path: P) -> DbResult<Self> {
        let mut opts = Options::default();
        opts.create_if_missing(true);
        opts.create_missing_column_families(true);

        let cf_names = [CF_EVENTS, CF_RM, CF_IDX, CF_TASKS, CF_LEASES, CF_CKPT];
        let cfs: Vec<ColumnFamilyDescriptor> = cf_names
            .iter()
            .map(|name| ColumnFamilyDescriptor::new(*name, Options::default()))
            .collect();

        let db = DBWithThreadMode::open_cf_descriptors(&opts, path, cfs)?;
        Ok(Self { db })
    }

    fn cf(&self, name: &str) -> DbResult<Arc<BoundColumnFamily<'_>>> {
        self.db
            .cf_handle(name)
            .ok_or_else(|| DbError::CfNotFound(name.to_string()))
    }

    pub fn get(&self, cf_name: &str, key: &str) -> DbResult<Option<Vec<u8>>> {
        let cf = self.cf(cf_name)?;
        Ok(self.db.get_cf(&cf, key.as_bytes())?)
    }

    pub fn get_json<T: serde::de::DeserializeOwned>(
        &self,
        cf_name: &str,
        key: &str,
    ) -> DbResult<Option<T>> {
        match self.get(cf_name, key)? {
            Some(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
            None => Ok(None),
        }
    }

    pub fn put(&self, cf_name: &str, key: &str, value: &[u8]) -> DbResult<()> {
        let cf = self.cf(cf_name)?;
        self.db.put_cf(&cf, key.as_bytes(), value)?;
        Ok(())
    }

    pub fn put_json<T: serde::Serialize>(
        &self,
        cf_name: &str,
        key: &str,
        value: &T,
    ) -> DbResult<()> {
        let bytes = serde_json::to_vec(value)?;
        self.put(cf_name, key, &bytes)
    }

    pub fn delete(&self, cf_name: &str, key: &str) -> DbResult<()> {
        let cf = self.cf(cf_name)?;
        self.db.delete_cf(&cf, key.as_bytes())?;
        Ok(())
    }

    pub fn prefix_scan(&self, cf_name: &str, prefix: &str) -> DbResult<Vec<(String, Vec<u8>)>> {
        let cf = self.cf(cf_name)?;
        let iter = self.db.iterator_cf(
            &cf,
            IteratorMode::From(prefix.as_bytes(), rocksdb::Direction::Forward),
        );

        let mut results = Vec::new();
        for item in iter {
            let (key, value) = item?;
            let key_str = String::from_utf8_lossy(&key).to_string();
            if !key_str.starts_with(prefix) {
                break;
            }
            results.push((key_str, value.to_vec()));
        }
        Ok(results)
    }

    pub fn prefix_scan_json<T: serde::de::DeserializeOwned>(
        &self,
        cf_name: &str,
        prefix: &str,
    ) -> DbResult<Vec<(String, T)>> {
        let raw = self.prefix_scan(cf_name, prefix)?;
        raw.into_iter()
            .map(|(k, v)| Ok((k, serde_json::from_slice(&v)?)))
            .collect()
    }

    pub fn prefix_scan_keys(&self, cf_name: &str, prefix: &str) -> DbResult<Vec<String>> {
        let cf = self.cf(cf_name)?;
        let iter = self.db.iterator_cf(
            &cf,
            IteratorMode::From(prefix.as_bytes(), rocksdb::Direction::Forward),
        );

        let mut results = Vec::new();
        for item in iter {
            let (key, _) = item?;
            let key_str = String::from_utf8_lossy(&key).to_string();
            if !key_str.starts_with(prefix) {
                break;
            }
            results.push(key_str);
        }
        Ok(results)
    }

    /// Scan from a start key (inclusive) with an optional prefix bound
    pub fn range_scan(
        &self,
        cf_name: &str,
        start: &str,
        prefix_bound: Option<&str>,
    ) -> DbResult<Vec<(String, Vec<u8>)>> {
        let cf = self.cf(cf_name)?;
        let iter = self.db.iterator_cf(
            &cf,
            IteratorMode::From(start.as_bytes(), rocksdb::Direction::Forward),
        );

        let mut results = Vec::new();
        for item in iter {
            let (key, value) = item?;
            let key_str = String::from_utf8_lossy(&key).to_string();
            if let Some(prefix) = prefix_bound {
                if !key_str.starts_with(prefix) {
                    break;
                }
            }
            results.push((key_str, value.to_vec()));
        }
        Ok(results)
    }

    pub fn write_batch(&self, batch: WriteBatch) -> DbResult<()> {
        let mut rocks_batch = RocksWriteBatch::default();

        for op in batch.ops {
            match op {
                BatchOp::Put { cf, key, value } => {
                    let cf_handle = self.cf(&cf)?;
                    rocks_batch.put_cf(&cf_handle, key.as_bytes(), &value);
                }
                BatchOp::Delete { cf, key } => {
                    let cf_handle = self.cf(&cf)?;
                    rocks_batch.delete_cf(&cf_handle, key.as_bytes());
                }
            }
        }

        // Use non-sync writes for better throughput
        // Data is still written to WAL, just not fsynced immediately
        let mut write_opts = WriteOptions::default();
        write_opts.disable_wal(false); // Keep WAL for durability
        write_opts.set_sync(false); // Don't fsync on every write

        self.db.write_opt(rocks_batch, &write_opts)?;
        Ok(())
    }
}

#[derive(Clone)]
pub enum BatchOp {
    Put {
        cf: String,
        key: String,
        value: Vec<u8>,
    },
    Delete {
        cf: String,
        key: String,
    },
}

#[derive(Default, Clone)]
pub struct WriteBatch {
    pub(crate) ops: Vec<BatchOp>,
}

impl WriteBatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn put(&mut self, cf: &str, key: &str, value: Vec<u8>) {
        self.ops.push(BatchOp::Put {
            cf: cf.to_string(),
            key: key.to_string(),
            value,
        });
    }

    pub fn put_json<T: serde::Serialize>(
        &mut self,
        cf: &str,
        key: &str,
        value: &T,
    ) -> Result<(), serde_json::Error> {
        let bytes = serde_json::to_vec(value)?;
        self.put(cf, key, bytes);
        Ok(())
    }

    pub fn delete(&mut self, cf: &str, key: &str) {
        self.ops.push(BatchOp::Delete {
            cf: cf.to_string(),
            key: key.to_string(),
        });
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }
}

pub type SharedDb = Arc<RocksDb>;
