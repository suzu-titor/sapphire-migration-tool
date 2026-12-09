use crate::{
    analyzer::Application,
    scanner::{Category, ScanReport, ScanRoot},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read},
    path::PathBuf,
};

const MAX_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Deserialize, Serialize)]
pub struct Session {
    pub roots: Vec<ScanRoot>,
    pub report: ScanReport,
    pub applications: Vec<Application>,
    pub included: Vec<Category>,
    pub excluded_files: HashSet<usize>,
}

fn location() -> io::Result<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(directory) = std::env::var_os("SAPPHIRE_UI_FIXTURE") {
        return Ok(PathBuf::from(directory).join("scan-v1.json"));
    }
    let mut path = dirs::data_local_dir().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "No local application data folder is available.",
        )
    })?;
    path.push("Sapphire Migration Tool");
    path.push("scan-v1.json");
    Ok(path)
}

pub fn save(session: &Session) -> io::Result<()> {
    let path = location()?;
    let directory = path.parent().expect("local data directory");
    std::fs::create_dir_all(directory)?;
    let staging = tempfile::NamedTempFile::new_in(directory)?;
    serde_json::to_writer(staging.as_file(), session)?;
    if staging.as_file().metadata()?.len() > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "This scan is too large to save as a session.",
        ));
    }
    staging.as_file().sync_all()?;
    staging.persist(path).map_err(|error| error.error)?;
    Ok(())
}

pub fn load() -> io::Result<Session> {
    let mut content = Vec::new();
    File::open(location()?)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut content)?;
    if content.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The saved scan exceeds the session size limit.",
        ));
    }
    Ok(serde_json::from_slice(&content)?)
}
