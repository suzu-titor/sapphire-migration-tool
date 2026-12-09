//! Isolated installation-media verification and guarded raw-image writer.
//!
//! Destructive target writes require:
//! 1. An authenticated 64-hex-digit SHA-256 checksum matching the source ISO before the target is opened.
//! 2. Pre-write device identity revalidation matching the earlier read-only inspection.
//! 3. Refusal of system disks, non-removable internal buses, backup disks, and the source ISO disk.
//! 4. Explicit approval and a device-specific confirmation token (unless `dry_run` is set).
//! 5. Mandatory byte-for-byte SHA-256 readback after flushing writes.

use crate::storage;
use crate::volumes::{self, Disk};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fmt,
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const SECTOR_SIZE: usize = 512;
const CHUNK_SIZE: usize = 1024 * 1024;

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DeviceIdentity {
    pub number: u32,
    pub device_path: PathBuf,
    pub model: String,
    pub serial: String,
    pub bus: String,
    pub capacity_bytes: u64,
    pub system: bool,
    pub access_paths: Vec<String>,
}

impl DeviceIdentity {
    pub fn from_windows_disk(disk: &Disk) -> Self {
        Self {
            number: disk.number,
            device_path: PathBuf::from(format!(r"\\.\PhysicalDrive{}", disk.number)),
            model: disk.model.clone(),
            serial: disk.serial.clone(),
            bus: disk.bus.clone(),
            capacity_bytes: disk.capacity,
            system: disk.system,
            access_paths: disk.access_paths.clone(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct WritePlan {
    pub image_path: PathBuf,
    pub image_sha256: String,
    pub expected_device: DeviceIdentity,
    pub backup_archive_path: Option<PathBuf>,
    pub backup_disk_number: Option<u32>,
    pub confirmation_token: String,
    pub dry_run: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WritePhase {
    HashImage,
    Write,
    Readback,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WriteProgress {
    pub phase: WritePhase,
    pub processed_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct WriteReport {
    pub device_number: u32,
    pub device_model: String,
    pub image_bytes: u64,
    pub image_sha256: String,
    pub bytes_written: u64,
    pub readback_verified: bool,
    pub dry_run: bool,
}

#[derive(Debug)]
pub enum MediaError {
    InvalidInput(String),
    ApprovalRequired(String),
    SystemDiskRefused(String),
    NonRemovableBusRefused(String),
    BackupDiskRefused(String),
    SourceDiskRefused(String),
    DeviceIdentityMismatch(String),
    InsufficientCapacity { required: u64, available: u64 },
    ChecksumMismatch { expected: String, actual: String },
    ReadbackMismatch { expected: String, actual: String },
    Disconnected { bytes_written: u64, detail: String },
    Canceled,
    Unsupported(String),
    Io(io::Error),
}

impl fmt::Display for MediaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(msg)
            | Self::ApprovalRequired(msg)
            | Self::SystemDiskRefused(msg)
            | Self::NonRemovableBusRefused(msg)
            | Self::BackupDiskRefused(msg)
            | Self::SourceDiskRefused(msg)
            | Self::DeviceIdentityMismatch(msg)
            | Self::Unsupported(msg) => f.write_str(msg),
            Self::InsufficientCapacity {
                required,
                available,
            } => write!(
                f,
                "Target device capacity ({available} bytes) is smaller than the installation image ({required} bytes)."
            ),
            Self::ChecksumMismatch { expected, actual } => write!(
                f,
                "Source ISO SHA-256 mismatch before writing (expected {expected}, observed {actual}). Target device was not modified."
            ),
            Self::ReadbackMismatch { expected, actual } => write!(
                f,
                "Target readback verification failed (expected {expected}, observed {actual}). Do not boot from this media; inspect the drive and retry."
            ),
            Self::Disconnected {
                bytes_written,
                detail,
            } => write!(
                f,
                "Target media disconnected or failed after writing {bytes_written} bytes ({detail}). The installation media is incomplete; your source ISO and migration backup remain untouched."
            ),
            Self::Canceled => f.write_str("Media operation canceled."),
            Self::Io(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for MediaError {}

impl From<io::Error> for MediaError {
    fn from(error: io::Error) -> Self {
        if error.kind() == io::ErrorKind::Interrupted {
            Self::Canceled
        } else {
            Self::Io(error)
        }
    }
}

/// Generates the explicit confirmation token tied to a specific disk number and exact capacity.
pub fn confirmation_token(device: &DeviceIdentity) -> String {
    format!("ERASE-DISK-{}-{}", device.number, device.capacity_bytes)
}

pub trait MediaTarget {
    fn write_chunk(&mut self, offset: u64, data: &[u8]) -> io::Result<()>;
    fn flush_all(&mut self) -> io::Result<()>;
    fn read_chunk(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<usize>;
}

pub trait MediaBackend {
    fn inspect_devices(&self) -> Result<Vec<DeviceIdentity>, MediaError>;
    fn inspect_device(&self, number: u32) -> Result<DeviceIdentity, MediaError>;
    fn system_drive(&self) -> Option<String>;
    fn open_target(&self, device: &DeviceIdentity) -> Result<Box<dyn MediaTarget>, MediaError>;
}

/// Validates a write plan against a freshly inspected device identity without opening the target.
pub fn validate_write_plan(
    plan: &WritePlan,
    revalidated: &DeviceIdentity,
    image_bytes: u64,
    system_drive: Option<&str>,
    approved: bool,
) -> Result<(), MediaError> {
    if !valid_sha256(&plan.image_sha256) {
        return Err(MediaError::InvalidInput(
            "Provide a 64-digit SHA-256 checksum from the authenticated publisher list.".into(),
        ));
    }
    if image_bytes == 0 {
        return Err(MediaError::InvalidInput(
            "Installation image cannot be empty.".into(),
        ));
    }
    if plan.expected_device.system || revalidated.system {
        return Err(MediaError::SystemDiskRefused(
            "Refusing to target a boot or operating-system disk.".into(),
        ));
    }
    if let Some(drive) = system_drive {
        if contains_drive(&revalidated.access_paths, drive)
            || contains_drive(&plan.expected_device.access_paths, drive)
        {
            return Err(MediaError::SystemDiskRefused(format!(
                "Refusing to target a disk mounted on the host system drive ({drive})."
            )));
        }
    }
    if !allowed_target_bus(&revalidated.bus) {
        return Err(MediaError::NonRemovableBusRefused(format!(
            "Refusing to write to bus type '{}'. Only removable USB/SD media or disposable virtual test images are permitted.",
            revalidated.bus
        )));
    }
    if plan.backup_disk_number == Some(revalidated.number) {
        return Err(MediaError::BackupDiskRefused(
            "Refusing to target the disk holding the migration backup.".into(),
        ));
    }
    if let Some(archive) = &plan.backup_archive_path {
        if path_on_device(archive, &revalidated.access_paths) {
            return Err(MediaError::BackupDiskRefused(
                "Refusing to target the disk containing the selected migration backup path.".into(),
            ));
        }
    }
    if path_on_device(&plan.image_path, &revalidated.access_paths) {
        return Err(MediaError::SourceDiskRefused(
            "Refusing to overwrite the disk that holds the source ISO image.".into(),
        ));
    }
    if !identities_match(&plan.expected_device, revalidated) {
        return Err(MediaError::DeviceIdentityMismatch(
            "Target device identity changed between inspection and write. Re-inspect connected drives before retrying.".into(),
        ));
    }
    let aligned_required = align_up(image_bytes, SECTOR_SIZE as u64);
    if aligned_required > revalidated.capacity_bytes {
        return Err(MediaError::InsufficientCapacity {
            required: aligned_required,
            available: revalidated.capacity_bytes,
        });
    }
    if !plan.dry_run {
        let expected_token = confirmation_token(revalidated);
        if !approved || plan.confirmation_token != expected_token {
            return Err(MediaError::ApprovalRequired(format!(
                "Explicit approval and confirmation token '{expected_token}' are required before erasing the target device."
            )));
        }
    }
    Ok(())
}

/// Executes a guarded, verified installation-media write using the supplied backend.
///
/// The source ISO is hashed and matched against `plan.image_sha256` before the target
/// device is opened. Device identity is revalidated immediately prior to opening the target.
pub fn execute_write(
    backend: &dyn MediaBackend,
    plan: &WritePlan,
    approved: bool,
    cancel: &AtomicBool,
    mut progress: impl FnMut(WriteProgress),
) -> Result<WriteReport, MediaError> {
    check_cancel(cancel)?;
    let mut image = storage::open_regular(&plan.image_path)?;
    let image_bytes = image.metadata()?.len();
    let system_drive = backend.system_drive();

    // Revalidate before hashing so system/backup disk misuse fails immediately.
    let revalidated = backend.inspect_device(plan.expected_device.number)?;
    validate_write_plan(
        plan,
        &revalidated,
        image_bytes,
        system_drive.as_deref(),
        approved,
    )?;

    // Verify source ISO integrity before opening target media for writing.
    let actual_sha256 = hash_image(&mut image, image_bytes, cancel, |processed| {
        progress(WriteProgress {
            phase: WritePhase::HashImage,
            processed_bytes: processed,
            total_bytes: image_bytes,
        });
    })?;
    let expected_sha256 = plan.image_sha256.to_ascii_lowercase();
    if actual_sha256 != expected_sha256 {
        return Err(MediaError::ChecksumMismatch {
            expected: expected_sha256,
            actual: actual_sha256,
        });
    }

    if plan.dry_run {
        return Ok(WriteReport {
            device_number: revalidated.number,
            device_model: revalidated.model,
            image_bytes,
            image_sha256: actual_sha256,
            bytes_written: 0,
            readback_verified: false,
            dry_run: true,
        });
    }

    // Revalidate device identity a second time immediately before opening the raw target.
    check_cancel(cancel)?;
    let final_device = backend.inspect_device(plan.expected_device.number)?;
    validate_write_plan(
        plan,
        &final_device,
        image_bytes,
        system_drive.as_deref(),
        approved,
    )?;

    let mut target = backend.open_target(&final_device)?;
    image.seek(SeekFrom::Start(0))?;
    let mut buffer = vec![0u8; CHUNK_SIZE];
    let mut written_logical = 0u64;
    let mut offset = 0u64;
    while written_logical < image_bytes {
        check_cancel(cancel)?;
        let filled = read_full_chunk(&mut image, &mut buffer, cancel)?;
        if filled == 0 {
            return Err(MediaError::InvalidInput(
                "Source ISO truncated while writing.".into(),
            ));
        }
        let aligned_len = align_up(filled as u64, SECTOR_SIZE as u64) as usize;
        if aligned_len > filled {
            buffer[filled..aligned_len].fill(0);
        }
        if let Err(error) = target.write_chunk(offset, &buffer[..aligned_len]) {
            return Err(classify_write_error(error, written_logical));
        }
        offset = offset.saturating_add(aligned_len as u64);
        written_logical = written_logical.saturating_add(filled as u64);
        progress(WriteProgress {
            phase: WritePhase::Write,
            processed_bytes: written_logical,
            total_bytes: image_bytes,
        });
    }
    if let Err(error) = target.flush_all() {
        return Err(classify_write_error(error, written_logical));
    }

    // Mandatory byte-for-byte readback verification from offset 0.
    let mut readback_hash = Sha256::new();
    let mut verified_bytes = 0u64;
    while verified_bytes < image_bytes {
        check_cancel(cancel)?;
        let remaining = (image_bytes - verified_bytes) as usize;
        let to_read = remaining.min(CHUNK_SIZE);
        let aligned_read = align_up(to_read as u64, SECTOR_SIZE as u64) as usize;
        let read_count = match target.read_chunk(verified_bytes, &mut buffer[..aligned_read]) {
            Ok(0) => {
                return Err(MediaError::Disconnected {
                    bytes_written: written_logical,
                    detail: "unexpected end of media during readback".into(),
                });
            }
            Ok(count) => count,
            Err(error) => return Err(classify_write_error(error, written_logical)),
        };
        let useful = read_count.min(remaining);
        readback_hash.update(&buffer[..useful]);
        verified_bytes = verified_bytes.saturating_add(useful as u64);
        progress(WriteProgress {
            phase: WritePhase::Readback,
            processed_bytes: verified_bytes,
            total_bytes: image_bytes,
        });
    }
    let observed_sha256 = format!("{:x}", readback_hash.finalize());
    if observed_sha256 != actual_sha256 {
        return Err(MediaError::ReadbackMismatch {
            expected: actual_sha256,
            actual: observed_sha256,
        });
    }

    Ok(WriteReport {
        device_number: final_device.number,
        device_model: final_device.model,
        image_bytes,
        image_sha256: actual_sha256,
        bytes_written: written_logical,
        readback_verified: true,
        dry_run: false,
    })
}

/// Disposable file-backed virtual disk backend for safe, repeatable testing.
///
/// Enforces fixed capacity bounds and sector-aligned writes without touching any host drive.
pub struct DisposableImageBackend {
    pub image_file: PathBuf,
    pub device: DeviceIdentity,
    pub host_system_drive: Option<String>,
}

impl DisposableImageBackend {
    pub fn new(
        image_file: PathBuf,
        number: u32,
        model: impl Into<String>,
        serial: impl Into<String>,
        capacity_bytes: u64,
    ) -> io::Result<Self> {
        let aligned_capacity = align_up(capacity_bytes, SECTOR_SIZE as u64);
        let file = OpenOptions::new()
            .create(true)
            .truncate(true)
            .read(true)
            .write(true)
            .open(&image_file)?;
        file.set_len(aligned_capacity)?;
        file.sync_all()?;
        Ok(Self {
            device: DeviceIdentity {
                number,
                device_path: image_file.clone(),
                model: model.into(),
                serial: serial.into(),
                bus: "FileBackedVirtual".into(),
                capacity_bytes: aligned_capacity,
                system: false,
                access_paths: Vec::new(),
            },
            image_file,
            host_system_drive: Some("C:".into()),
        })
    }
}

struct FileImageTarget {
    file: File,
    capacity_bytes: u64,
}

impl MediaTarget for FileImageTarget {
    fn write_chunk(&mut self, offset: u64, data: &[u8]) -> io::Result<()> {
        if !offset.is_multiple_of(SECTOR_SIZE as u64) || !data.len().is_multiple_of(SECTOR_SIZE) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Raw media writes must be 512-byte sector aligned",
            ));
        }
        let end = offset
            .checked_add(data.len() as u64)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Write offset overflow"))?;
        if end > self.capacity_bytes {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "Write exceeds disposable image capacity",
            ));
        }
        self.file.seek(SeekFrom::Start(offset))?;
        self.file.write_all(data)
    }

    fn flush_all(&mut self) -> io::Result<()> {
        self.file.sync_all()
    }

    fn read_chunk(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
        self.file.seek(SeekFrom::Start(offset))?;
        let mut total = 0;
        while total < buf.len() {
            match self.file.read(&mut buf[total..]) {
                Ok(0) => break,
                Ok(n) => total += n,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            }
        }
        Ok(total)
    }
}

impl MediaBackend for DisposableImageBackend {
    fn inspect_devices(&self) -> Result<Vec<DeviceIdentity>, MediaError> {
        Ok(vec![self.device.clone()])
    }

    fn inspect_device(&self, number: u32) -> Result<DeviceIdentity, MediaError> {
        if self.device.number == number {
            Ok(self.device.clone())
        } else {
            Err(MediaError::DeviceIdentityMismatch(format!(
                "Disposable virtual disk {number} was not found."
            )))
        }
    }

    fn system_drive(&self) -> Option<String> {
        self.host_system_drive.clone()
    }

    fn open_target(&self, device: &DeviceIdentity) -> Result<Box<dyn MediaTarget>, MediaError> {
        if device.device_path != self.image_file {
            return Err(MediaError::DeviceIdentityMismatch(
                "Disposable target path mismatch.".into(),
            ));
        }
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.image_file)?;
        Ok(Box::new(FileImageTarget {
            file,
            capacity_bytes: self.device.capacity_bytes,
        }))
    }
}

/// Host Windows physical-disk backend: live read-only inspection and dry-run validation.
///
/// Direct physical raw-sector writing remains gated until Win32 volume lock/dismount
/// (`FSCTL_LOCK_VOLUME` / `FSCTL_DISMOUNT_VOLUME`) is verified in a disposable Windows VM.
pub struct HostPhysicalBackend;

impl MediaBackend for HostPhysicalBackend {
    fn inspect_devices(&self) -> Result<Vec<DeviceIdentity>, MediaError> {
        let disks = volumes::physical_disks()?;
        Ok(disks
            .iter()
            .map(DeviceIdentity::from_windows_disk)
            .collect())
    }

    fn inspect_device(&self, number: u32) -> Result<DeviceIdentity, MediaError> {
        self.inspect_devices()?
            .into_iter()
            .find(|disk| disk.number == number)
            .ok_or_else(|| {
                MediaError::DeviceIdentityMismatch(format!(
                    "Physical disk {number} is no longer connected."
                ))
            })
    }

    fn system_drive(&self) -> Option<String> {
        #[cfg(windows)]
        {
            std::env::var("SystemDrive").ok()
        }
        #[cfg(not(windows))]
        {
            None
        }
    }

    fn open_target(&self, _device: &DeviceIdentity) -> Result<Box<dyn MediaTarget>, MediaError> {
        Err(MediaError::Unsupported(
            "Live physical USB raw writing is gated pending disposable Windows VM verification of volume lock/dismount. Use --dry-run to validate device identity and ISO integrity, or --disposable-image for virtual disk testing.".into(),
        ))
    }
}

fn hash_image(
    file: &mut File,
    total_bytes: u64,
    cancel: &AtomicBool,
    mut progress: impl FnMut(u64),
) -> Result<String, MediaError> {
    file.seek(SeekFrom::Start(0))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; CHUNK_SIZE.min(total_bytes.max(1) as usize)];
    let mut processed = 0u64;
    loop {
        check_cancel(cancel)?;
        let read = match file.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        processed = processed.saturating_add(read as u64);
        if processed > total_bytes {
            return Err(MediaError::InvalidInput(
                "Source ISO grew while being hashed.".into(),
            ));
        }
        progress(processed);
    }
    if processed != total_bytes {
        return Err(MediaError::InvalidInput(
            "Source ISO size changed while being hashed.".into(),
        ));
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn read_full_chunk(
    file: &mut File,
    buffer: &mut [u8],
    cancel: &AtomicBool,
) -> Result<usize, MediaError> {
    let mut filled = 0;
    while filled < buffer.len() {
        check_cancel(cancel)?;
        match file.read(&mut buffer[filled..]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(MediaError::Io(error)),
        }
    }
    Ok(filled)
}

fn classify_write_error(error: io::Error, bytes_written: u64) -> MediaError {
    if error.kind() == io::ErrorKind::Interrupted {
        return MediaError::Canceled;
    }
    MediaError::Disconnected {
        bytes_written,
        detail: error.to_string(),
    }
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), MediaError> {
    if cancel.load(Ordering::Relaxed) {
        Err(MediaError::Canceled)
    } else {
        Ok(())
    }
}

fn valid_sha256(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn allowed_target_bus(bus: &str) -> bool {
    matches!(
        bus.trim().to_ascii_lowercase().as_str(),
        "usb" | "sd" | "mmc" | "filebackedvirtual" | "virtual"
    )
}

fn identities_match(expected: &DeviceIdentity, observed: &DeviceIdentity) -> bool {
    expected.number == observed.number
        && expected.device_path == observed.device_path
        && expected.model == observed.model
        && expected.serial == observed.serial
        && expected.bus.eq_ignore_ascii_case(&observed.bus)
        && expected.capacity_bytes == observed.capacity_bytes
        && expected.system == observed.system
}

fn contains_drive(access_paths: &[String], drive: &str) -> bool {
    let drive = normalize_path_prefix(drive);
    !drive.is_empty()
        && access_paths.iter().any(|mount| {
            let mount = normalize_path_prefix(mount);
            mount == drive
                || mount
                    .strip_prefix(&drive)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
}

fn path_on_device(path: &Path, access_paths: &[String]) -> bool {
    let Some(raw) = path.to_str() else {
        return false;
    };
    let normalized = normalize_path_prefix(raw);
    access_paths.iter().any(|mount| {
        let mount = normalize_path_prefix(mount);
        !mount.is_empty()
            && normalized
                .strip_prefix(&mount)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

fn normalize_path_prefix(raw: &str) -> String {
    let normalized = raw.trim().replace('\\', "/").to_lowercase();
    normalized
        .strip_prefix("//?/")
        .unwrap_or(&normalized)
        .trim_end_matches('/')
        .to_owned()
}

fn align_up(value: u64, alignment: u64) -> u64 {
    if alignment == 0 {
        value
    } else {
        value.div_ceil(alignment).saturating_mul(alignment)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn write_fixture_iso(dir: &Path, bytes: &[u8]) -> (PathBuf, String) {
        let iso = dir.join("ubuntu-synthetic.iso");
        std::fs::write(&iso, bytes).unwrap();
        let sha = format!("{:x}", Sha256::digest(bytes));
        (iso, sha)
    }

    fn plan_for(iso: PathBuf, sha: String, device: DeviceIdentity, dry_run: bool) -> WritePlan {
        let token = confirmation_token(&device);
        WritePlan {
            image_path: iso,
            image_sha256: sha,
            expected_device: device,
            backup_archive_path: None,
            backup_disk_number: None,
            confirmation_token: token,
            dry_run,
        }
    }

    #[test]
    fn writes_and_verifies_disposable_image_byte_for_byte_with_sector_padding() {
        let dir = tempfile::tempdir().unwrap();
        // Deliberately non-sector-aligned length to test 512-byte sector padding + exact readback.
        let payload: Vec<u8> = (0..(SECTOR_SIZE * 5 + 137))
            .map(|i| ((i * 73 + 19) % 256) as u8)
            .collect();
        let (iso, sha) = write_fixture_iso(dir.path(), &payload);
        let vdisk = dir.path().join("disposable-usb.img");
        let backend = DisposableImageBackend::new(
            vdisk.clone(),
            2,
            "Disposable USB Fixture",
            "SN-QA-001",
            64 * 1024,
        )
        .unwrap();

        let plan = plan_for(iso, sha.clone(), backend.device.clone(), false);
        let cancel = AtomicBool::new(false);
        let mut phases = Vec::new();
        let report = execute_write(&backend, &plan, true, &cancel, |p| {
            if phases.last() != Some(&p.phase) {
                phases.push(p.phase);
            }
        })
        .unwrap();

        assert_eq!(
            phases,
            vec![
                WritePhase::HashImage,
                WritePhase::Write,
                WritePhase::Readback
            ]
        );
        assert_eq!(report.bytes_written, payload.len() as u64);
        assert!(report.readback_verified);
        assert!(!report.dry_run);
        assert_eq!(report.image_sha256, sha);

        let stored = std::fs::read(&vdisk).unwrap();
        assert_eq!(stored.len(), 64 * 1024);
        assert_eq!(&stored[..payload.len()], payload.as_slice());
        assert!(
            stored[payload.len()..align_up(payload.len() as u64, 512) as usize]
                .iter()
                .all(|&b| b == 0)
        );
    }

    #[test]
    fn dry_run_verifies_iso_without_modifying_disposable_image() {
        let dir = tempfile::tempdir().unwrap();
        let (iso, sha) = write_fixture_iso(dir.path(), b"synthetic iso content for dry run");
        let vdisk = dir.path().join("dry-run.img");
        let backend =
            DisposableImageBackend::new(vdisk.clone(), 2, "Dry Run Disk", "SN-DRY", 8192).unwrap();
        let plan = plan_for(iso, sha, backend.device.clone(), true);
        let report =
            execute_write(&backend, &plan, false, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(report.dry_run);
        assert_eq!(report.bytes_written, 0);
        assert!(!report.readback_verified);
        assert!(std::fs::read(&vdisk).unwrap().iter().all(|&b| b == 0));
    }

    #[test]
    fn refuses_system_disk_internal_bus_backup_disk_and_source_disk() {
        let dir = tempfile::tempdir().unwrap();
        let (iso, sha) = write_fixture_iso(dir.path(), b"iso bytes");
        let vdisk = dir.path().join("target.img");

        // 1. System disk flag
        let mut sys_backend =
            DisposableImageBackend::new(vdisk.clone(), 0, "OS NVMe", "SN-0", 16384).unwrap();
        sys_backend.device.system = true;
        let plan = plan_for(iso.clone(), sha.clone(), sys_backend.device.clone(), false);
        assert!(matches!(
            execute_write(&sys_backend, &plan, true, &AtomicBool::new(false), |_| {}),
            Err(MediaError::SystemDiskRefused(_))
        ));

        // 2. Host SystemDrive mount path even if system flag is false
        let mut c_backend =
            DisposableImageBackend::new(vdisk.clone(), 1, "Mounted C", "SN-1", 16384).unwrap();
        c_backend.device.access_paths = vec![r"C:\".into()];
        let plan = plan_for(iso.clone(), sha.clone(), c_backend.device.clone(), false);
        assert!(matches!(
            execute_write(&c_backend, &plan, true, &AtomicBool::new(false), |_| {}),
            Err(MediaError::SystemDiskRefused(_))
        ));

        // 3. Non-removable internal NVMe/SATA bus
        let mut nvme_backend =
            DisposableImageBackend::new(vdisk.clone(), 1, "Internal SSD", "SN-NVME", 16384)
                .unwrap();
        nvme_backend.device.bus = "NVMe".into();
        let plan = plan_for(iso.clone(), sha.clone(), nvme_backend.device.clone(), false);
        assert!(matches!(
            execute_write(&nvme_backend, &plan, true, &AtomicBool::new(false), |_| {}),
            Err(MediaError::NonRemovableBusRefused(_))
        ));

        // 4. Backup disk refusal (by disk number and by archive path)
        let mut bak_backend =
            DisposableImageBackend::new(vdisk.clone(), 2, "Backup USB", "SN-BAK", 16384).unwrap();
        bak_backend.device.bus = "USB".into();
        bak_backend.device.access_paths = vec![r"E:\".into()];
        let mut plan_by_num = plan_for(iso.clone(), sha.clone(), bak_backend.device.clone(), false);
        plan_by_num.backup_disk_number = Some(2);
        assert!(matches!(
            execute_write(
                &bak_backend,
                &plan_by_num,
                true,
                &AtomicBool::new(false),
                |_| {}
            ),
            Err(MediaError::BackupDiskRefused(_))
        ));
        let mut plan_by_path =
            plan_for(iso.clone(), sha.clone(), bak_backend.device.clone(), false);
        plan_by_path.backup_archive_path = Some(PathBuf::from(r"\\?\e:\Sapphire Migration"));
        assert!(matches!(
            execute_write(
                &bak_backend,
                &plan_by_path,
                true,
                &AtomicBool::new(false),
                |_| {}
            ),
            Err(MediaError::BackupDiskRefused(_))
        ));

        // 5. Source ISO residing on target disk
        let mut src_backend =
            DisposableImageBackend::new(vdisk, 3, "Source ISO USB", "SN-SRC", 16384).unwrap();
        src_backend.host_system_drive = Some("Z:".into());
        src_backend.device.access_paths = vec![dir.path().to_string_lossy().into_owned()];
        let plan_src = plan_for(iso, sha, src_backend.device.clone(), false);
        assert!(matches!(
            execute_write(
                &src_backend,
                &plan_src,
                true,
                &AtomicBool::new(false),
                |_| {}
            ),
            Err(MediaError::SourceDiskRefused(_))
        ));
    }

    #[test]
    fn refuses_missing_approval_bad_checksum_small_disk_and_identity_drift() {
        let dir = tempfile::tempdir().unwrap();
        let (iso, sha) = write_fixture_iso(dir.path(), &vec![0xAB; 4096]);
        let vdisk = dir.path().join("checks.img");
        let backend = DisposableImageBackend::new(vdisk.clone(), 2, "USB A", "SN-A", 8192).unwrap();

        // Missing approval / wrong token
        let plan = plan_for(iso.clone(), sha.clone(), backend.device.clone(), false);
        assert!(matches!(
            execute_write(&backend, &plan, false, &AtomicBool::new(false), |_| {}),
            Err(MediaError::ApprovalRequired(_))
        ));
        let mut bad_token = plan.clone();
        bad_token.confirmation_token = "WRONG".into();
        assert!(matches!(
            execute_write(&backend, &bad_token, true, &AtomicBool::new(false), |_| {}),
            Err(MediaError::ApprovalRequired(_))
        ));

        // Checksum mismatch leaves target untouched
        let mut bad_sha = plan.clone();
        bad_sha.image_sha256 = "0".repeat(64);
        assert!(matches!(
            execute_write(&backend, &bad_sha, true, &AtomicBool::new(false), |_| {}),
            Err(MediaError::ChecksumMismatch { .. })
        ));
        assert!(std::fs::read(&vdisk).unwrap().iter().all(|&b| b == 0));

        // Insufficient capacity
        let tiny_disk = dir.path().join("tiny.img");
        let tiny_backend =
            DisposableImageBackend::new(tiny_disk, 3, "Tiny USB", "SN-TINY", 2048).unwrap();
        let tiny_plan = plan_for(iso.clone(), sha.clone(), tiny_backend.device.clone(), false);
        assert!(matches!(
            execute_write(
                &tiny_backend,
                &tiny_plan,
                true,
                &AtomicBool::new(false),
                |_| {}
            ),
            Err(MediaError::InsufficientCapacity { .. })
        ));

        // Pre-write device identity drift (serial changed before opening target)
        let mut drifted_plan = plan;
        drifted_plan.expected_device.serial = "SN-DIFFERENT".into();
        assert!(matches!(
            execute_write(
                &backend,
                &drifted_plan,
                true,
                &AtomicBool::new(false),
                |_| {}
            ),
            Err(MediaError::DeviceIdentityMismatch(_))
        ));
    }

    struct FaultBackend {
        inner: DisposableImageBackend,
        fail_write_after: Mutex<Option<usize>>,
        corrupt_readback: bool,
        drift_on_second_inspect: Mutex<bool>,
    }

    struct FaultTarget {
        inner: Box<dyn MediaTarget>,
        fail_after: Option<usize>,
        writes_seen: usize,
        corrupt_readback: bool,
    }

    impl MediaTarget for FaultTarget {
        fn write_chunk(&mut self, offset: u64, data: &[u8]) -> io::Result<()> {
            if self
                .fail_after
                .is_some_and(|limit| self.writes_seen >= limit)
            {
                return Err(io::Error::new(
                    io::ErrorKind::BrokenPipe,
                    "simulated USB disconnect",
                ));
            }
            self.writes_seen += 1;
            self.inner.write_chunk(offset, data)
        }

        fn flush_all(&mut self) -> io::Result<()> {
            self.inner.flush_all()
        }

        fn read_chunk(&mut self, offset: u64, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.inner.read_chunk(offset, buf)?;
            if self.corrupt_readback && n > 0 {
                buf[0] ^= 0xFF;
            }
            Ok(n)
        }
    }

    impl MediaBackend for FaultBackend {
        fn inspect_devices(&self) -> Result<Vec<DeviceIdentity>, MediaError> {
            self.inner.inspect_devices()
        }

        fn inspect_device(&self, number: u32) -> Result<DeviceIdentity, MediaError> {
            let mut device = self.inner.inspect_device(number)?;
            let mut drift = self.drift_on_second_inspect.lock().unwrap();
            if *drift {
                // Only drift on the pre-open revalidation call after first validation succeeds.
                *drift = false;
            } else if self.fail_write_after.lock().unwrap().is_none() && !self.corrupt_readback {
                device.serial = "SWAPPED-USB-SERIAL".into();
            }
            Ok(device)
        }

        fn system_drive(&self) -> Option<String> {
            self.inner.system_drive()
        }

        fn open_target(&self, device: &DeviceIdentity) -> Result<Box<dyn MediaTarget>, MediaError> {
            let inner = self.inner.open_target(device)?;
            Ok(Box::new(FaultTarget {
                inner,
                fail_after: *self.fail_write_after.lock().unwrap(),
                writes_seen: 0,
                corrupt_readback: self.corrupt_readback,
            }))
        }
    }

    #[test]
    fn handles_disconnect_recovery_readback_corruption_and_toctou_swap() {
        let dir = tempfile::tempdir().unwrap();
        let payload = vec![0x5Au8; CHUNK_SIZE + 1024];
        let (iso, sha) = write_fixture_iso(dir.path(), &payload);
        let vdisk = dir.path().join("fault.img");

        // 1. Mid-write disconnect after 1st chunk, followed by clean retry
        let base = DisposableImageBackend::new(
            vdisk.clone(),
            2,
            "Disconnect USB",
            "SN-DISC",
            2 * 1024 * 1024,
        )
        .unwrap();
        let plan = plan_for(iso.clone(), sha.clone(), base.device.clone(), false);
        let fault = FaultBackend {
            inner: base,
            fail_write_after: Mutex::new(Some(1)),
            corrupt_readback: false,
            drift_on_second_inspect: Mutex::new(true),
        };
        let err = execute_write(&fault, &plan, true, &AtomicBool::new(false), |_| {}).unwrap_err();
        assert!(matches!(
            err,
            MediaError::Disconnected {
                bytes_written,
                ..
            } if bytes_written == CHUNK_SIZE as u64
        ));
        assert_eq!(std::fs::read(&iso).unwrap(), payload);

        // Retry after "reconnect" succeeds and verifies byte-for-byte
        let recovered =
            execute_write(&fault.inner, &plan, true, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(recovered.readback_verified);

        // 2. Silent corruption detected on readback
        let base_corrupt = DisposableImageBackend::new(
            vdisk.clone(),
            2,
            "Corrupt USB",
            "SN-CORR",
            2 * 1024 * 1024,
        )
        .unwrap();
        let plan_corrupt = plan_for(iso.clone(), sha.clone(), base_corrupt.device.clone(), false);
        let corrupt_backend = FaultBackend {
            inner: base_corrupt,
            fail_write_after: Mutex::new(None),
            corrupt_readback: true,
            drift_on_second_inspect: Mutex::new(true),
        };
        assert!(matches!(
            execute_write(
                &corrupt_backend,
                &plan_corrupt,
                true,
                &AtomicBool::new(false),
                |_| {}
            ),
            Err(MediaError::ReadbackMismatch { .. })
        ));

        // 3. TOCTOU USB swap between initial inspection and final pre-open revalidation
        let base_swap =
            DisposableImageBackend::new(vdisk, 2, "Swap USB", "SN-ORIG", 2 * 1024 * 1024).unwrap();
        let plan_swap = plan_for(iso, sha, base_swap.device.clone(), false);
        let swap_backend = FaultBackend {
            inner: base_swap,
            fail_write_after: Mutex::new(None),
            corrupt_readback: false,
            drift_on_second_inspect: Mutex::new(true),
        };
        assert!(matches!(
            execute_write(
                &swap_backend,
                &plan_swap,
                true,
                &AtomicBool::new(false),
                |_| {}
            ),
            Err(MediaError::DeviceIdentityMismatch(_))
        ));
    }
}
