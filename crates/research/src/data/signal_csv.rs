//! The `navier signals` CSV reader the calibration, microprice and viz loaders share: open the
//! file, resolve columns by header name, iterate rows.

use std::fs::File;
use std::path::Path;

use csv::{Reader, StringRecord, StringRecordsIter};

use crate::ResearchError;
use crate::data::SignalColumn;

/// An open signal CSV with its header row resolved.
pub(crate) struct SignalCsv {
    rdr: Reader<File>,
    head: StringRecord,
}

impl SignalCsv {
    /// Open `path` and read its header row.
    pub(crate) fn open(path: &Path) -> Result<Self, ResearchError> {
        let file = File::open(path).map_err(|source| ResearchError::Open {
            path: path.to_path_buf(),
            source,
        })?;
        let mut rdr = Reader::from_reader(file);
        let head = rdr.headers()?.clone();
        Ok(Self { rdr, head })
    }

    /// The index of `column` in the header row.
    pub(crate) fn column(&self, column: SignalColumn) -> Result<usize, ResearchError> {
        self.head()
            .iter()
            .position(|h| h == column.header())
            .ok_or(ResearchError::MissingColumn(column))
    }

    /// The data rows, after the header.
    pub(crate) fn records(&mut self) -> StringRecordsIter<'_, File> {
        self.rdr.records()
    }

    const fn head(&self) -> &StringRecord {
        &self.head
    }
}
