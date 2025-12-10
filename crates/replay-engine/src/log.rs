//! Event log persistence.
//!
//! Two implementations:
//! - [`MemoryEventLog`] — `Vec<EventEnvelope>` for tests.
//! - [`FileEventLog`] — append-only binary file.
//!
//! ## File format
//!
//! Each record: `[u32 len][bincode-encoded EventEnvelope][u32 crc32]`.
//! `len` is little-endian; CRC-32 (IEEE 802.3) covers the payload only.
//!
//! ## Guarantees
//!
//! - **append-only**: existing records are never overwritten or truncated.
//! - Streaming reads via `read_all` (GB-scale logs are fine).
//! - Corrupted records are reported via [`ReplayError::Corrupted`].

use std::fs::{File, OpenOptions};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use tracing::debug;

use crate::error::ReplayError;
use crate::event::EventEnvelope;

/// Abstract event-log interface.
pub trait EventLog {
    /// Append an envelope; returns the written `seq`.
    fn append(&mut self, envelope: &EventEnvelope) -> Result<u64, ReplayError>;

    /// Number of records.
    fn len(&self) -> usize;

    /// Whether the log is empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Read every record into a `Vec` (use for small/medium logs).
    fn read_all(&self) -> Result<Vec<EventEnvelope>, ReplayError>;
}

/// In-memory event log (test/dev use).
#[derive(Debug, Default)]
pub struct MemoryEventLog {
    events: Vec<EventEnvelope>,
}

impl MemoryEventLog {
    /// Create an empty log.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Snapshot the contained events (test helper).
    #[must_use]
    pub fn snapshot(&self) -> Vec<EventEnvelope> {
        self.events.clone()
    }
}

impl EventLog for MemoryEventLog {
    fn append(&mut self, envelope: &EventEnvelope) -> Result<u64, ReplayError> {
        if let Some(last) = self.events.last() {
            if envelope.seq <= last.seq {
                return Err(ReplayError::SeqGap {
                    expected: last.seq + 1,
                    got: envelope.seq,
                });
            }
        }
        let seq = envelope.seq;
        self.events.push(envelope.clone());
        Ok(seq)
    }

    fn len(&self) -> usize {
        self.events.len()
    }

    fn read_all(&self) -> Result<Vec<EventEnvelope>, ReplayError> {
        Ok(self.events.clone())
    }
}

/// Append-only file-backed event log.
///
/// Write path: `append()` → bincode serialize → `[u32 len][payload][u32 crc]`.
/// Call [`FileEventLog::sync`] to force flush + `fsync`.
pub struct FileEventLog {
    path: PathBuf,
    writer: BufWriter<File>,
    count: usize,
    last_seq: Option<u64>,
}

impl FileEventLog {
    /// Open (or create) a log file.
    ///
    /// If the file already exists, scans existing records to recover the
    /// record count and the last `seq`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, ReplayError> {
        let path = path.as_ref().to_path_buf();

        let (count, last_seq) = if path.exists() {
            let f = File::open(&path)?;
            let mut reader = BufReader::new(f);
            count_and_last_seq(&mut reader)?
        } else {
            (0, None)
        };

        let f = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(&path)?;
        let writer = BufWriter::new(f);

        debug!(?path, count, ?last_seq, "FileEventLog opened");

        Ok(Self {
            path,
            writer,
            count,
            last_seq,
        })
    }

    /// Flush the buffer and `fsync` to durable storage.
    ///
    /// `fsync` is slow (bound by disk IOPS); high-throughput systems
    /// typically batch fsyncs across N events.
    pub fn sync(&mut self) -> Result<(), ReplayError> {
        self.writer.flush()?;
        self.writer.get_ref().sync_data()?;
        Ok(())
    }

    /// Log file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl EventLog for FileEventLog {
    fn append(&mut self, envelope: &EventEnvelope) -> Result<u64, ReplayError> {
        if let Some(last) = self.last_seq {
            if envelope.seq <= last {
                return Err(ReplayError::SeqGap {
                    expected: last + 1,
                    got: envelope.seq,
                });
            }
        }

        let payload = bincode::serialize(envelope)?;
        let len = u32::try_from(payload.len())
            .map_err(|_| ReplayError::Corrupted("event too large".into()))?;
        let crc = crc32_compute(&payload);

        self.writer.write_all(&len.to_le_bytes())?;
        self.writer.write_all(&payload)?;
        self.writer.write_all(&crc.to_le_bytes())?;
        // No immediate fsync; caller invokes sync() to commit.

        self.count += 1;
        self.last_seq = Some(envelope.seq);
        Ok(envelope.seq)
    }

    fn len(&self) -> usize {
        self.count
    }

    fn read_all(&self) -> Result<Vec<EventEnvelope>, ReplayError> {
        let f = File::open(&self.path)?;
        let mut reader = BufReader::new(f);
        let mut events = Vec::with_capacity(self.count);

        loop {
            match read_one(&mut reader)? {
                Some(env) => events.push(env),
                None => break,
            }
        }
        Ok(events)
    }
}

// Record format: [u32 len][payload][u32 crc]
// Returns Ok(None) on clean EOF, Ok(Some(env)) on a record, Err on
// corruption or IO failure.
fn read_one<R: Read>(r: &mut R) -> Result<Option<EventEnvelope>, ReplayError> {
    let mut len_buf = [0u8; 4];
    match r.read_exact(&mut len_buf) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e.into()),
    }
    let len = u32::from_le_bytes(len_buf) as usize;
    if len > 16 * 1024 * 1024 {
        return Err(ReplayError::Corrupted(format!("absurd len {len}")));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    let mut crc_buf = [0u8; 4];
    r.read_exact(&mut crc_buf)?;
    let stored_crc = u32::from_le_bytes(crc_buf);
    let actual_crc = crc32_compute(&payload);
    if stored_crc != actual_crc {
        return Err(ReplayError::Corrupted(format!(
            "crc mismatch: stored=0x{stored_crc:08x} actual=0x{actual_crc:08x}"
        )));
    }
    let env: EventEnvelope = bincode::deserialize(&payload)?;
    Ok(Some(env))
}

fn count_and_last_seq<R: Read + Seek>(r: &mut R) -> Result<(usize, Option<u64>), ReplayError> {
    r.seek(SeekFrom::Start(0))?;
    let mut count = 0;
    let mut last = None;
    while let Some(env) = read_one(r)? {
        count += 1;
        last = Some(env.seq);
    }
    Ok((count, last))
}

// CRC-32 (IEEE 802.3 polynomial), bit-by-bit implementation.
// Avoids adding a `crc` dependency; ~1 ns/byte is adequate for event-log
// throughput.

const CRC32_POLY: u32 = 0xEDB8_8320;

fn crc32_compute(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ CRC32_POLY
            } else {
                crc >> 1
            };
        }
    }
    !crc
}
