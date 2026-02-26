use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::common::{Error, Result, SyncPolicy};

const WAL_FILE_NAME: &str = "wal.log";
const RECORD_PUT: u8 = 1;
const RECORD_DELETE: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WalOp {
    Put(Vec<u8>, Vec<u8>),
    Delete(Vec<u8>),
}


#[derive(Debug)]
pub struct Wal {
    path: PathBuf,
    writer: BufWriter<File>,
}

impl Wal {
    pub fn open(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join(WAL_FILE_NAME);
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(&path)?;
        Ok(Self { 
            path, 
            writer: BufWriter::new(file)  
        })
    }

    pub fn append_put(&mut self, key: &[u8], value: &[u8], sync: SyncPolicy) -> Result<()> {
        self.append_record(RECORD_PUT, key, value, sync)
    }

    pub fn append_delete(&mut self, key: &[u8], sync: SyncPolicy) -> Result<()> {
        self.append_record(RECORD_DELETE, key, &[], sync)
    }

    pub fn replay(&self) -> Result<Vec<WalOp>> {
        let buf = std::fs::read(&self.path)?;
        let mut pos = 0usize;
        let mut ops = Vec::new();

        while pos < buf.len() {
            if buf.len() - pos < 4 {
                break;
            }
            let payload_len = u32::from_le_bytes(buf[pos..pos + 4].try_into().unwrap()) as usize;
            pos += 4;

            if buf.len() - pos < payload_len {
                break;
            }

            let rec = &buf[pos..pos + payload_len];
            pos += payload_len;  // next record

            if rec.len() < 9 {
                return Err(Error::Corruption("record header too short".to_string()));
            }

            let typ = rec[0];
            let key_len = u32::from_le_bytes(rec[1..5].try_into().unwrap()) as usize;
            let value_len = u32::from_le_bytes(rec[5..9].try_into().unwrap()) as usize;

            let expected = 1 + 4 + 4 + key_len + value_len;
            if rec.len() != expected {
                return Err(Error::Corruption("record length mismatch".to_string()));
            }

            let key_start = 9;
            let key_end = key_start + key_len;
            let val_end = key_end + value_len;

            let key = rec[key_start..key_end].to_vec();
            let value = rec[key_end..val_end].to_vec();

            match typ {
                RECORD_PUT => ops.push(WalOp::Put(key, value)),
                RECORD_DELETE => {
                    if value_len != 0 {
                        return Err(Error::Corruption(
                            "delete record must have empty value".to_string(),
                        ));
                    }
                    ops.push(WalOp::Delete(key));
                }
                _ => {
                    return Err(Error::Corruption(format!("unknown record type: {}", typ)));
                }
            }            
        }
        Ok(ops)
    }

    fn append_record(&mut self,  typ: u8, key: &[u8], value: &[u8], sync: SyncPolicy) -> Result<()> {
        let payload_len = 1 + 4 + 4 + key.len() + value.len();
        let mut payload = Vec::with_capacity(payload_len);

        payload.push(typ);
        payload.extend_from_slice(&(key.len() as u32).to_le_bytes());
        payload.extend_from_slice(&(value.len() as u32).to_le_bytes());
        payload.extend_from_slice(key);
        payload.extend_from_slice(value);

        self.writer
            .write_all(&(payload.len() as u32).to_le_bytes())?;        
        self.writer.write_all(&payload)?;

        match sync {
            SyncPolicy::Always => {
                self.writer.flush()?;
                self.writer.get_ref().sync_data()?;
            }
            SyncPolicy::Never => {}
        }
        Ok(())
    }
    
}
