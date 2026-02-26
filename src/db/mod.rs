use crate::common::{Config, Error, Result};
use crate::wal::{Wal, WalOp};
use crate::memtable::{MemTable};

#[derive(Debug)]
pub struct DB {
    config: Config,
    memtable: MemTable,
    wal: Wal,
}

impl DB {
    pub fn open(config: Config) -> Result<Self> {
        config.validate()?;
        std::fs::create_dir_all(&config.data_dir)?;
        let wal = Wal::open(&config.data_dir)?;
        let ops = wal.replay()?;
        let mut memtable = MemTable::new();
        for op in ops {
            match op {
                WalOp::Put(k, v) => memtable.put(&k, &v),
                WalOp::Delete(k) => memtable.delete(&k),

            }
        }

        Ok(Self {
            config,
            memtable,
            wal})
    }
    pub fn put(&mut self, key: &[u8], value: &[u8]) -> Result<()> {
        if key.is_empty() {
            return Err(Error::EmptyKey);
        }
        self.wal.append_put(key, value, self.config.sync_policy)?;
        self.memtable.put(key, value);
        Ok(())
    }

    pub fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        if key.is_empty() {
            return Err(Error::EmptyKey);
        }
        Ok(self.memtable.get(key))
    }

    pub fn delete(&mut self, key: &[u8]) -> Result<()> {
        if key.is_empty() {
            return Err(Error::EmptyKey);
        }
        self.wal.append_delete(key, self.config.sync_policy)?;
        self.memtable.delete(key);
        Ok(())
    }

    pub fn config(&self) -> &Config {
        &self.config
    }
}



#[cfg(test)]
mod tests {
    use std::{path::PathBuf};

    use super::DB;
    use crate::common::{Config, Error};

    fn test_config(name: &str) ->Config {
        Config { data_dir: PathBuf::from(format!("/tmp/minidb_lsm_{name}")), 
                 ..Config::default()  
        }
    }

    #[test]
    fn put_get_round_trip() {
        let mut db = DB::open(test_config("put_get_round_trip")).unwrap();
        db.put(b"k1", b"v1").unwrap();
        assert_eq!(db.get(b"k1").unwrap(), Some(b"v1".to_vec()));
    }

    #[test]
    fn delete_returns_none() {
        let mut db = DB::open(test_config("delete_returns_none")).unwrap();
        db.put(b"k1", b"v1").unwrap();
        db.delete(b"k1").unwrap();
        assert_eq!(db.get(b"k1").unwrap(), None);
    }

    #[test]
    fn empty_key_is_error() {
        let mut db = DB::open(test_config("empty_key_is_error")).unwrap();
        assert!(matches!(db.put(b"", b"v"), Err(Error::EmptyKey)));
        assert!(matches!(db.get(b""), Err(Error::EmptyKey)));
        assert!(matches!(db.delete(b""), Err(Error::EmptyKey)));
    }


    #[test]
    fn reopen_recovers_from_wal() {
        let cfg = test_config("reopen_recovers_from_wal");
        {
            let mut db = DB::open(cfg.clone()).unwrap();
            db.put(b"k1", b"v1").unwrap();
        } // drop
        let db2 = DB::open(cfg).unwrap();
        assert_eq!(db2.get(b"k1").unwrap(), Some(b"v1".to_vec()));
}
}

