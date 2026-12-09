use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File, FileTimes, OpenOptions},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tempfile::NamedTempFile;

const VERSION: u32 = 1;
pub(crate) const MANIFEST: &str = "manifest.json";
pub(crate) const MAX_MANIFEST: u64 = 128 * 1024 * 1024;
const BUFFER_SIZE: usize = 128 * 1024;
const NANOS_PER_SECOND: i128 = 1_000_000_000;

#[derive(Debug, Clone)]
pub struct BackupInput {
    pub source: PathBuf,
    pub relative_path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub files: Vec<FileRecord>,
    #[serde(default)]
    pub metadata: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileRecord {
    #[serde(with = "portable_path")]
    pub relative_path: PathBuf,
    pub size: u64,
    pub sha256: String,
    pub modified: Option<Timestamp>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timestamp {
    pub seconds: i64,
    pub nanoseconds: u32,
}

impl Timestamp {
    fn as_system_time(self) -> io::Result<SystemTime> {
        let nanoseconds =
            i128::from(self.seconds) * NANOS_PER_SECOND + i128::from(self.nanoseconds);
        let magnitude = nanoseconds.unsigned_abs();
        let duration = Duration::new(
            (magnitude / NANOS_PER_SECOND as u128) as u64,
            (magnitude % NANOS_PER_SECOND as u128) as u32,
        );
        let time = if nanoseconds < 0 {
            UNIX_EPOCH.checked_sub(duration)
        } else {
            UNIX_EPOCH.checked_add(duration)
        };
        time.ok_or_else(|| invalid_data("File timestamp is outside the operating system range"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Backup,
    Verify,
    Restore,
}

#[derive(Debug, Clone, Copy)]
pub struct Progress {
    pub phase: Phase,
    pub completed_files: usize,
    pub total_files: usize,
    pub processed_bytes: u64,
}

#[derive(Debug, Default)]
pub struct RestoreReport {
    pub restored: usize,
    pub already_present: usize,
    pub conflicts: Vec<PathBuf>,
}

pub fn backup(
    destination: &Path,
    files: &[BackupInput],
    cancel: &AtomicBool,
    progress: impl FnMut(Progress),
) -> io::Result<Manifest> {
    backup_with_metadata(
        destination,
        files,
        serde_json::Value::Null,
        cancel,
        progress,
    )
}

pub fn backup_with_metadata(
    destination: &Path,
    files: &[BackupInput],
    metadata: serde_json::Value,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> io::Result<Manifest> {
    check_cancel(cancel)?;
    validate_paths(files.iter().map(|file| file.relative_path.as_path()))?;
    let root = ensure_directory(destination, true)?;
    let _lock = lock_backup(&root)?;
    if root.join(MANIFEST).symlink_metadata().is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "This destination already contains a migration manifest. Verify that archive or choose a new destination.",
        ));
    }

    let objects = ensure_directory(&root.join("objects"), true)?;
    let journal = ensure_directory(&root.join("journal"), true)?;
    let mut records = Vec::with_capacity(files.len());
    let mut state = new_progress(Phase::Backup, files.len(), &mut progress);
    for input in files {
        check_cancel(cancel)?;
        let mut source = open_regular(&input.source)?;
        if fs::canonicalize(&input.source)?.starts_with(&root) {
            return Err(invalid_input(
                "A selected source is inside the archive destination",
            ));
        }
        let before = source.metadata()?;
        let modified = stamp(&before);
        let key = format!(
            "{:x}",
            Sha256::digest(portable_path::encode(&input.relative_path)?)
        );
        let receipt = journal.join(key);
        let previous = match read_json::<FileRecord>(&receipt, 128 * 1024) {
            Ok(record) => Some(record),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(error),
        };

        let mut advance = |bytes| {
            state.processed_bytes = state.processed_bytes.saturating_add(bytes);
            progress(state);
        };
        let mut reused = None;
        if let Some(previous) = &previous {
            if previous.relative_path == input.relative_path
                && previous.size == before.len()
                && previous.modified == modified
                && valid_digest(&previous.sha256)
            {
                let (size, digest) = stream(&mut source, None, before.len(), cancel, |_| {})?;
                if size == previous.size && digest == previous.sha256 {
                    match open_regular(&object_path(&objects, &digest)) {
                        Ok(mut existing) => {
                            check_content(&mut existing, previous, cancel, |_| {})?;
                            advance(size);
                            reused = Some(previous.clone());
                        }
                        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                        Err(error) => return Err(error),
                    }
                }
            }
        }

        let was_reused = reused.is_some();
        let record = if let Some(record) = reused {
            record
        } else {
            use std::io::{Seek, SeekFrom};
            source.seek(SeekFrom::Start(0))?;
            let mut staged = NamedTempFile::new_in(&root)?;
            let (size, sha256) = stream(
                &mut source,
                Some(staged.as_file_mut()),
                before.len(),
                cancel,
                &mut advance,
            )?;
            let record = FileRecord {
                relative_path: input.relative_path.clone(),
                size,
                sha256,
                modified,
            };
            let object = object_path(&objects, &record.sha256);
            ensure_directory(object.parent().expect("object shard"), true)?;
            match publish(staged, &object) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let mut existing = open_regular(&object)?;
                    check_content(&mut existing, &record, cancel, |_| {})?;
                }
                Err(error) => return Err(error),
            }
            record
        };
        let after = source.metadata()?;
        if record.size != before.len() || before.len() != after.len() || modified != stamp(&after) {
            return Err(io::Error::other(format!(
                "A source file changed during backup. Close the program using it and retry: {}",
                input.relative_path.display()
            )));
        }

        if !was_reused {
            if previous.is_some() {
                write_json_replace(&journal, &receipt, &record, 128 * 1024)?;
            } else {
                match write_json(&journal, &receipt, &record, 128 * 1024) {
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    outcome => outcome?,
                }
            }
        }
        records.push(record);
        state.completed_files += 1;
        progress(state);
    }

    let manifest = Manifest {
        version: VERSION,
        files: records,
        metadata,
    };
    validate_manifest(&manifest)?;
    verify_data(&objects, &manifest, cancel, &mut progress)?;
    check_cancel(cancel)?;
    write_json(&root, &root.join(MANIFEST), &manifest, MAX_MANIFEST)?;
    if read_json::<Manifest>(&root.join(MANIFEST), MAX_MANIFEST)? != manifest {
        return Err(invalid_data(
            "Stored manifest differs from the verified migration plan",
        ));
    }
    Ok(manifest)
}

pub fn verify(
    archive: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> io::Result<Manifest> {
    check_cancel(cancel)?;
    let root = ensure_directory(archive, false)?;
    let manifest: Manifest = read_json(&root.join(MANIFEST), MAX_MANIFEST)?;
    validate_manifest(&manifest)?;
    let objects = ensure_directory(&root.join("objects"), false)?;
    verify_data(&objects, &manifest, cancel, &mut progress)?;
    Ok(manifest)
}

pub(crate) fn validate_manifest(manifest: &Manifest) -> io::Result<()> {
    if manifest.version != VERSION {
        return Err(invalid_data("Unsupported Sapphire archive version"));
    }
    validate_paths(
        manifest
            .files
            .iter()
            .map(|file| file.relative_path.as_path()),
    )?;
    for record in &manifest.files {
        if !valid_digest(&record.sha256)
            || record.modified.is_some_and(|modified| {
                modified.nanoseconds >= 1_000_000_000
                    || !(-11_644_473_600..=253_402_300_799).contains(&modified.seconds)
            })
        {
            return Err(invalid_data("Invalid file integrity or timestamp metadata"));
        }
    }
    Ok(())
}

pub fn restore(
    archive: &Path,
    destination: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> io::Result<RestoreReport> {
    restore_with_mapping(archive, destination, cancel, &mut progress, |path| {
        Ok(path.to_path_buf())
    })
}

/// The callback may translate a logical path into a different relative path under destination.
pub fn restore_with_mapping(
    archive: &Path,
    destination: &Path,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
    map: impl Fn(&Path) -> io::Result<PathBuf>,
) -> io::Result<RestoreReport> {
    let manifest = verify(archive, cancel, &mut progress)?;
    let mapped = manifest
        .files
        .iter()
        .map(|record| map(&record.relative_path))
        .collect::<io::Result<Vec<_>>>()?;
    validate_paths(mapped.iter().map(PathBuf::as_path))?;
    let archive_root = ensure_directory(archive, false)?;
    let planned_root = prospective_directory(destination)?;
    if planned_root.starts_with(&archive_root) || archive_root.starts_with(&planned_root) {
        return Err(invalid_input(
            "Choose a restoration directory separate from the backup archive",
        ));
    }
    let root = ensure_directory(&planned_root, true)?;

    let mut report = RestoreReport::default();
    let objects = archive_root.join("objects");
    let mut state = new_progress(Phase::Restore, manifest.files.len(), &mut progress);
    for (record, relative) in manifest.files.iter().zip(mapped) {
        check_cancel(cancel)?;
        let target = root.join(&relative);
        if target.starts_with(&archive_root) {
            return Err(invalid_input(
                "A restoration path points into the backup archive",
            ));
        }
        let mut advance = |bytes| {
            state.processed_bytes = state.processed_bytes.saturating_add(bytes);
            progress(state);
        };
        match restore_one(&objects, &target, record, cancel, &mut advance)? {
            RestoreOutcome::Restored => report.restored += 1,
            RestoreOutcome::Existing => report.already_present += 1,
            RestoreOutcome::Conflict => report.conflicts.push(relative),
        }
        state.completed_files += 1;
        progress(state);
    }
    Ok(report)
}

enum RestoreOutcome {
    Restored,
    Existing,
    Conflict,
}

fn restore_one(
    objects: &Path,
    target: &Path,
    record: &FileRecord,
    cancel: &AtomicBool,
    advance: &mut impl FnMut(u64),
) -> io::Result<RestoreOutcome> {
    let parent = target
        .parent()
        .ok_or_else(|| invalid_input("Missing destination parent"))?;
    match ensure_directory(parent, true) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return Ok(RestoreOutcome::Conflict);
        }
        outcome => {
            outcome?;
        }
    }
    match target.symlink_metadata() {
        Ok(meta) if unsafe_metadata(&meta) || !meta.is_file() => {
            return Ok(RestoreOutcome::Conflict);
        }
        Ok(meta) => {
            if meta.len() == record.size {
                let (size, digest) = stream(
                    &mut open_regular(target)?,
                    None,
                    meta.len(),
                    cancel,
                    advance,
                )?;
                if size == record.size && digest == record.sha256 {
                    return Ok(RestoreOutcome::Existing);
                }
            }
            return Ok(RestoreOutcome::Conflict);
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }

    let mut source = open_regular(&object_path(objects, &record.sha256))?;
    let mut staged = NamedTempFile::new_in(parent)?;
    let (size, digest) = stream(
        &mut source,
        Some(staged.as_file_mut()),
        record.size,
        cancel,
        advance,
    )?;
    if size != record.size || digest != record.sha256 {
        return Err(invalid_data("Archive data changed during restoration"));
    }
    if let Some(modified) = record.modified {
        staged
            .as_file()
            .set_times(FileTimes::new().set_modified(modified.as_system_time()?))?;
    }
    check_cancel(cancel)?;
    match publish(staged, target) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            return Ok(RestoreOutcome::Conflict);
        }
        outcome => outcome?,
    }
    check_content(&mut open_regular(target)?, record, cancel, |_| {})?;
    Ok(RestoreOutcome::Restored)
}

fn verify_data(
    objects: &Path,
    manifest: &Manifest,
    cancel: &AtomicBool,
    progress: &mut impl FnMut(Progress),
) -> io::Result<()> {
    let mut state = new_progress(Phase::Verify, manifest.files.len(), progress);
    let mut seen = HashSet::new();
    for record in &manifest.files {
        check_cancel(cancel)?;
        if seen.insert((&record.sha256, record.size)) {
            let mut file = open_regular(&object_path(objects, &record.sha256))?;
            check_content(&mut file, record, cancel, |bytes| {
                state.processed_bytes = state.processed_bytes.saturating_add(bytes);
                progress(state);
            })?;
        }
        state.completed_files += 1;
        progress(state);
    }
    check_cancel(cancel)
}

fn new_progress(phase: Phase, total_files: usize, progress: &mut impl FnMut(Progress)) -> Progress {
    let state = Progress {
        phase,
        completed_files: 0,
        total_files,
        processed_bytes: 0,
    };
    progress(state);
    state
}

fn check_content(
    file: &mut File,
    record: &FileRecord,
    cancel: &AtomicBool,
    progress: impl FnMut(u64),
) -> io::Result<()> {
    if file.metadata()?.len() != record.size {
        return Err(invalid_data(format!(
            "Size verification failed for {}",
            record.relative_path.display()
        )));
    }
    let (size, digest) = stream(file, None, record.size, cancel, progress)?;
    if size != record.size || digest != record.sha256 {
        return Err(invalid_data(format!(
            "Content verification failed for {}",
            record.relative_path.display()
        )));
    }
    Ok(())
}

fn stream(
    source: &mut File,
    mut destination: Option<&mut File>,
    maximum: u64,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> io::Result<(u64, String)> {
    let mut hash = Sha256::new();
    let buffer_size = maximum.clamp(1, BUFFER_SIZE as u64) as usize;
    let mut buffer = vec![0; buffer_size];
    let mut size = 0_u64;
    loop {
        check_cancel(cancel)?;
        let read = match source.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            count => count?,
        };
        if read == 0 {
            break;
        }
        size = size
            .checked_add(read as u64)
            .ok_or_else(|| invalid_data("File size overflow"))?;
        if size > maximum {
            return Err(invalid_data("File grew while it was being read"));
        }
        let chunk = &buffer[..read];
        hash.update(chunk);
        if let Some(output) = destination.as_deref_mut() {
            output.write_all(chunk)?;
        }
        progress(read as u64);
    }
    Ok((size, format!("{:x}", hash.finalize())))
}

pub(crate) fn ensure_directory(path: &Path, create: bool) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let mut current = PathBuf::new();
    for part in absolute.components() {
        match part {
            Component::ParentDir => return Err(invalid_input("Parent traversal is unsupported")),
            Component::CurDir => continue,
            Component::Prefix(_) => {
                current.push(part.as_os_str());
                continue;
            }
            Component::RootDir | Component::Normal(_) => current.push(part.as_os_str()),
        }
        let metadata = match current.symlink_metadata() {
            Err(error) if create && error.kind() == io::ErrorKind::NotFound => {
                match create_directory(&current) {
                    Ok(()) => {}
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error),
                }
                current.symlink_metadata()?
            }
            result => result?,
        };
        if unsafe_metadata(&metadata) || !metadata.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("Expected a regular directory at {}", current.display()),
            ));
        }
    }
    fs::canonicalize(current)
}

pub(crate) fn create_directory(path: &Path) -> io::Result<()> {
    let builder = fs::DirBuilder::new();
    #[cfg(unix)]
    let builder = {
        use std::os::unix::fs::DirBuilderExt;
        let mut builder = builder;
        builder.mode(0o700);
        builder
    };
    builder.create(path)?;
    sync_parent(path)
}

fn prospective_directory(path: &Path) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    if absolute
        .components()
        .any(|component| component == Component::ParentDir)
    {
        return Err(invalid_input("Parent traversal is unsupported"));
    }
    for ancestor in absolute.ancestors().filter(|ancestor| ancestor.has_root()) {
        match ensure_directory(ancestor, false) {
            Ok(canonical) => {
                let suffix = absolute.strip_prefix(ancestor).map_err(invalid_input)?;
                return Ok(canonical.join(suffix));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        "Restoration volume unavailable",
    ))
}

pub(crate) fn open_regular(path: &Path) -> io::Result<File> {
    let absolute = std::path::absolute(path)?;
    let parent = absolute
        .parent()
        .ok_or_else(|| invalid_input("Missing file parent"))?;
    let name = absolute
        .file_name()
        .ok_or_else(|| invalid_input("Missing file name"))?;
    let path = ensure_directory(parent, false)?.join(name);
    let metadata = path.symlink_metadata()?;
    if unsafe_metadata(&metadata) || !metadata.is_file() {
        return Err(invalid_input("Expected a regular, locally available file"));
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if unsafe_metadata(&metadata) || !metadata.is_file() {
        return Err(invalid_input(
            "File no longer refers to a regular, locally available file",
        ));
    }
    Ok(file)
}

fn unsafe_metadata(metadata: &fs::Metadata) -> bool {
    let is_symlink = metadata.file_type().is_symlink();
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const REPARSE: u32 = 0x0400;
        const OFFLINE: u32 = 0x1000;
        const RECALL_ON_OPEN: u32 = 0x0004_0000;
        const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
        is_symlink
            || metadata.file_attributes()
                & (REPARSE | OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS)
                != 0
    }
    #[cfg(not(windows))]
    is_symlink
}

fn stamp(metadata: &fs::Metadata) -> Option<Timestamp> {
    let time = metadata.modified().ok()?;
    let nanoseconds = match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_nanos() as i128,
        Err(error) => -(error.duration().as_nanos() as i128),
    };
    Some(Timestamp {
        seconds: i64::try_from(nanoseconds.div_euclid(NANOS_PER_SECOND)).ok()?,
        nanoseconds: nanoseconds.rem_euclid(NANOS_PER_SECOND) as u32,
    })
}

pub(crate) fn publish(staged: NamedTempFile, destination: &Path) -> io::Result<()> {
    staged.as_file().sync_all()?;
    staged
        .persist_noclobber(destination)
        .map_err(|failure| failure.error)?;
    sync_parent(destination)
}

#[cfg(unix)]
pub(crate) fn sync_parent(path: &Path) -> io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| invalid_input("Missing destination parent"))?;
    File::open(parent)?.sync_all()
}

#[cfg(not(unix))]
pub(crate) fn sync_parent(_path: &Path) -> io::Result<()> {
    Ok(())
}

fn lock_backup(root: &Path) -> io::Result<File> {
    let path = root.join(".sapphire-backup.lock");
    let lock = match open_regular(&path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            match publish(NamedTempFile::new_in(root)?, &path) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                result => result?,
            }
            open_regular(&path)?
        }
        result => result?,
    };
    fs2::FileExt::try_lock_exclusive(&lock).map_err(|error| {
        if error.raw_os_error() == fs2::lock_contended_error().raw_os_error() {
            io::Error::new(
                io::ErrorKind::WouldBlock,
                "Another backup is using this archive",
            )
        } else {
            error
        }
    })?;
    Ok(lock)
}

pub(crate) fn write_json<T: Serialize>(
    directory: &Path,
    target: &Path,
    value: &T,
    limit: u64,
) -> io::Result<()> {
    let staged = stage_json(directory, value, limit)?;
    publish(staged, target)
}

fn write_json_replace<T: Serialize>(
    directory: &Path,
    target: &Path,
    value: &T,
    limit: u64,
) -> io::Result<()> {
    let staged = stage_json(directory, value, limit)?;
    staged.as_file().sync_all()?;
    staged.persist(target).map_err(|failure| failure.error)?;
    sync_parent(target)
}

fn stage_json<T: Serialize>(directory: &Path, value: &T, limit: u64) -> io::Result<NamedTempFile> {
    let staged = NamedTempFile::new_in(directory)?;
    let mut buffer = io::BufWriter::new(staged.as_file());
    serde_json::to_writer(&mut buffer, value).map_err(io::Error::other)?;
    buffer.flush()?;
    drop(buffer);
    if staged.as_file().metadata()?.len() > limit {
        return Err(invalid_input(
            "Archive metadata exceeds the supported size limit",
        ));
    }
    Ok(staged)
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path, limit: u64) -> io::Result<T> {
    let file = open_regular(path)?;
    if file.metadata()?.len() > limit {
        return Err(invalid_data(
            "Archive metadata exceeds the supported size limit",
        ));
    }
    serde_json::from_reader(io::BufReader::new(file.take(limit + 1))).map_err(invalid_data)
}

pub(crate) fn object_path(objects: &Path, digest: &str) -> PathBuf {
    objects.join(&digest[..2]).join(digest)
}

fn valid_digest(digest: &str) -> bool {
    digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Checks whether a logical migration path is portable across Windows and Linux.
pub fn is_valid_portable_path(path: &Path) -> bool {
    portable_path::encode(path).is_ok()
}

fn validate_paths<'a>(paths: impl IntoIterator<Item = &'a Path>) -> io::Result<()> {
    let mut files = HashSet::new();
    for path in paths {
        let portable = portable_path::encode(path)?.to_lowercase();
        if !files.insert(portable) {
            return Err(invalid_input(format!(
                "Archive contains duplicate or case-colliding path: {}",
                path.display()
            )));
        }
    }
    for file in &files {
        for (index, _) in file.match_indices('/') {
            if files.contains(&file[..index]) {
                return Err(invalid_input(format!(
                    "A file conflicts with a directory in the archive: {}",
                    &file[..index]
                )));
            }
        }
    }
    Ok(())
}

mod portable_path {
    use super::{invalid_input, Component, Path, PathBuf};
    use serde::{de::Error as _, ser::Error as _, Deserialize, Deserializer, Serializer};
    use std::io;

    pub fn encode(path: &Path) -> io::Result<String> {
        let mut parts = Vec::new();
        for part in path.components() {
            let Component::Normal(part) = part else {
                return Err(invalid_input("Migration paths must be relative"));
            };
            let part = part
                .to_str()
                .ok_or_else(|| invalid_input("Unsupported non-Unicode filename"))?;
            if !valid_part(part) {
                return Err(invalid_input(
                    "A filename is incompatible with the migration format",
                ));
            }
            parts.push(part);
        }
        if parts.is_empty() {
            return Err(invalid_input("Empty migration path"));
        }
        Ok(parts.join("/"))
    }

    fn valid_part(part: &str) -> bool {
        if part.is_empty()
            || part.ends_with(['.', ' '])
            || part
                .chars()
                .any(|ch| ch.is_control() || "\\/:*?\"<>|".contains(ch))
        {
            return false;
        }
        let stem = part
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        let device_number = |number: &str| {
            matches!(
                number,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        };
        !(matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        ) || stem.strip_prefix("COM").is_some_and(device_number)
            || stem.strip_prefix("LPT").is_some_and(device_number))
    }

    pub fn serialize<S: Serializer>(path: &Path, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&encode(path).map_err(S::Error::custom)?)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<PathBuf, D::Error> {
        let value = String::deserialize(deserializer)?;
        let mut path = PathBuf::new();
        for part in value.split('/') {
            if !valid_part(part) {
                return Err(D::Error::custom("Invalid portable migration path"));
            }
            path.push(part);
        }
        Ok(path)
    }
}

pub(crate) fn check_cancel(cancel: &AtomicBool) -> io::Result<()> {
    if cancel.load(Ordering::Relaxed) {
        return Err(io::Error::new(
            io::ErrorKind::Interrupted,
            "Migration paused",
        ));
    }
    Ok(())
}

fn invalid_data(message: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn invalid_input(message: impl Into<Box<dyn std::error::Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(root: &Path, name: &str, content: &[u8]) -> BackupInput {
        let source = root.join(name);
        fs::write(&source, content).unwrap();
        BackupInput {
            source,
            relative_path: Path::new("Documents").join(name),
        }
    }

    #[test]
    fn verifies_and_restores_unicode_files_and_resumes_conflicts() {
        let fixture_root = tempfile::tempdir().unwrap();
        let root = fixture_root.path();
        let input = fixture(root, "ملف – 写真.txt", b"selected file");
        let archive = root.join("archive");
        let destination = root.join("output");
        let active = AtomicBool::new(false);

        let manifest = backup(&archive, std::slice::from_ref(&input), &active, |_| {}).unwrap();
        assert_eq!(manifest.files[0].size, 13);
        assert!(fs::read_to_string(archive.join(MANIFEST))
            .unwrap()
            .contains("Documents/"));
        assert_eq!(
            verify(&archive, &active, |_| {}).unwrap().files,
            manifest.files
        );
        let first = restore(&archive, &destination, &active, |_| {}).unwrap();
        assert_eq!(first.restored, 1);
        let target = destination.join(&input.relative_path);
        assert_eq!(fs::read(&target).unwrap(), b"selected file");
        let second = restore(&archive, &destination, &active, |_| {}).unwrap();
        assert_eq!(second.already_present, 1);
        fs::write(&target, b"local changes").unwrap();
        let third = restore(&archive, &destination, &active, |_| {}).unwrap();
        assert_eq!(third.conflicts, vec![input.relative_path]);
        assert_eq!(fs::read(&target).unwrap(), b"local changes");
    }

    #[test]
    fn resumes_after_cancellation_without_committing_an_incomplete_manifest() {
        let fixture_root = tempfile::tempdir().unwrap();
        let root = fixture_root.path();
        let files = [
            fixture(root, "01.txt", b"one"),
            fixture(root, "02.txt", b"two"),
        ];
        let archive = root.join("archive");
        let cancel = AtomicBool::new(false);

        let error = backup(&archive, &files, &cancel, |event| {
            if event.phase == Phase::Backup && event.completed_files == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert!(!archive.join(MANIFEST).exists());
        assert_eq!(fs::read_dir(archive.join("journal")).unwrap().count(), 1);
        cancel.store(false, Ordering::Relaxed);
        let manifest = backup(&archive, &files, &cancel, |_| {}).unwrap();
        assert_eq!(manifest.files.len(), 2);

        let destination = root.join("output");
        let early_restore = restore(&archive, &destination, &cancel, |event| {
            if event.phase == Phase::Restore && event.completed_files == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(
            early_restore.unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        cancel.store(false, Ordering::Relaxed);
        let recovered = restore(&archive, &destination, &cancel, |_| {}).unwrap();
        assert_eq!(recovered.already_present, 1);
        assert_eq!(recovered.restored, 1);
    }

    #[test]
    fn corrupt_objects_block_restoration_before_writing_destination() {
        let fixture_root = tempfile::tempdir().unwrap();
        let root = fixture_root.path();
        let archive = root.join("archive");
        let destination = root.join("output");
        let active = AtomicBool::new(false);
        let input = fixture(root, "test.txt", b"valid");
        let manifest = backup(&archive, &[input], &active, |_| {}).unwrap();
        let object = object_path(&archive.join("objects"), &manifest.files[0].sha256);
        fs::write(object, b"wrong").unwrap();

        assert!(verify(&archive, &active, |_| {}).is_err());
        assert!(restore(&archive, &destination, &active, |_| {}).is_err());
        assert!(!destination.exists());
    }

    #[test]
    fn rejects_restoring_inside_the_archive_without_creating_directories() {
        let fixture_root = tempfile::tempdir().unwrap();
        let root = fixture_root.path();
        let archive = root.join("archive");
        let nested = archive.join("unused/restore");
        let active = AtomicBool::new(false);
        let input = fixture(root, "test.txt", b"test");
        backup(&archive, &[input], &active, |_| {}).unwrap();
        assert!(restore(&archive, &nested, &active, |_| {}).is_err());
        assert!(!archive.join("unused").exists());
    }

    #[test]
    fn rejects_unsafe_and_colliding_portable_paths() {
        assert!(portable_path::encode(Path::new("Documents/../outside")).is_err());
        assert!(portable_path::encode(Path::new("Documents/COM1.txt")).is_err());
        assert!(validate_paths([Path::new("Documents/a"), Path::new("Documents/a/b")]).is_err());
        assert!(validate_paths([Path::new("Documents/a"), Path::new("documents/A")]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn preserves_existing_destination_symlinks() {
        use std::os::unix::fs::symlink;

        let fixture_root = tempfile::tempdir().unwrap();
        let root = fixture_root.path();
        let destination = root.join("output");
        let archive = root.join("archive");
        let outside = root.join("outside.txt");
        fs::write(&outside, b"keep outside fixture").unwrap();
        let input = fixture(root, "test.txt", b"archive content");
        let relative = input.relative_path.clone();
        let active = AtomicBool::new(false);
        backup(&archive, &[input], &active, |_| {}).unwrap();
        fs::create_dir_all(destination.join("Documents")).unwrap();
        symlink(&outside, destination.join(&relative)).unwrap();
        let report = restore(&archive, &destination, &active, |_| {}).unwrap();
        assert_eq!(report.conflicts, vec![relative]);
        assert_eq!(fs::read(&outside).unwrap(), b"keep outside fixture");
    }

    #[test]
    fn resumes_when_first_file_changed_and_deduplicates_identical_objects() {
        let fixture_root = tempfile::tempdir().unwrap();
        let root = fixture_root.path();
        let first = fixture(root, "01.txt", b"initial");
        let second = fixture(root, "02.txt", b"updated");
        let archive = root.join("archive");
        let cancel = AtomicBool::new(false);

        let err = backup(&archive, &[first.clone(), second.clone()], &cancel, |ev| {
            if ev.phase == Phase::Backup && ev.completed_files == 1 {
                cancel.store(true, Ordering::Relaxed);
            }
        })
        .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);

        // Modify first file to match second file's content before resuming.
        fs::write(&first.source, b"updated").unwrap();
        cancel.store(false, Ordering::Relaxed);
        let mut max_backup_bytes = 0;
        let manifest = backup(&archive, &[first.clone(), second.clone()], &cancel, |ev| {
            if ev.phase == Phase::Backup {
                max_backup_bytes = max_backup_bytes.max(ev.processed_bytes);
            }
        })
        .unwrap();
        assert_eq!(manifest.files.len(), 2);
        assert_eq!(manifest.files[0].sha256, manifest.files[1].sha256);
        assert_eq!(max_backup_bytes, 14);

        let destination = root.join("restored");
        let report = restore(&archive, &destination, &cancel, |_| {}).unwrap();
        assert_eq!(report.restored, 2);
        assert_eq!(
            fs::read(destination.join(&first.relative_path)).unwrap(),
            b"updated"
        );
        assert_eq!(
            fs::read(destination.join(&second.relative_path)).unwrap(),
            b"updated"
        );
    }

    #[test]
    fn rejects_hostile_manifests_during_verify_and_restore() {
        let fixture_root = tempfile::tempdir().unwrap();
        let root = fixture_root.path();
        let active = AtomicBool::new(false);
        let valid_hash = format!("{:x}", Sha256::digest(b"ok"));

        let cases = [
            // Path traversal
            format!(
                r#"{{"version":1,"files":[{{"relative_path":"../escape.txt","size":2,"sha256":"{valid_hash}","modified":null}}],"metadata":null}}"#
            ),
            // Unsupported version
            format!(
                r#"{{"version":2,"files":[{{"relative_path":"Documents/a.txt","size":2,"sha256":"{valid_hash}","modified":null}}],"metadata":null}}"#
            ),
            // Uppercase SHA-256
            format!(
                r#"{{"version":1,"files":[{{"relative_path":"Documents/a.txt","size":2,"sha256":"{}","modified":null}}],"metadata":null}}"#,
                valid_hash.to_uppercase()
            ),
            // Out-of-range nanoseconds
            format!(
                r#"{{"version":1,"files":[{{"relative_path":"Documents/a.txt","size":2,"sha256":"{valid_hash}","modified":{{"seconds":100,"nanoseconds":1000000000}}}}],"metadata":null}}"#
            ),
        ];

        for (index, manifest_json) in cases.iter().enumerate() {
            let archive = root.join(format!("hostile-{index}"));
            let objects = archive.join("objects").join(&valid_hash[..2]);
            fs::create_dir_all(&objects).unwrap();
            fs::write(objects.join(&valid_hash), b"ok").unwrap();
            fs::write(archive.join(MANIFEST), manifest_json).unwrap();
            let dst = root.join(format!("dst-{index}"));
            assert!(verify(&archive, &active, |_| {}).is_err(), "case {index}");
            assert!(
                restore(&archive, &dst, &active, |_| {}).is_err(),
                "case {index}"
            );
            assert!(!dst.exists(), "case {index} created destination");
        }
    }
}
