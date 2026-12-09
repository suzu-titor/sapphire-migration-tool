use crate::scanner::{Category, ScannedFile};
use crate::storage::{self, BackupInput};
use sha2::{Digest, Sha256};
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

pub const UBUNTU: &str = "https://ubuntu.com/download/desktop";
pub const MINT: &str = "https://linuxmint.com/download.php";

pub fn backup_inputs(files: &[ScannedFile], included: &[Category]) -> Vec<BackupInput> {
    files
        .iter()
        .filter(|file| included.contains(&file.category))
        .map(|file| BackupInput {
            source: file.source.clone(),
            relative_path: file.destination.clone(),
        })
        .collect()
}

pub fn iso_checksum(
    image: &Path,
    expected: &str,
    canceled: &AtomicBool,
    mut progress: impl FnMut(u64, u64),
) -> io::Result<()> {
    if expected.len() != 64 || !expected.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Enter a 64-digit SHA-256 checksum from the authenticated publisher checksum list.",
        ));
    }
    let mut image = storage::open_regular(image)?;
    let metadata = image.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Select an ISO file.",
        ));
    }
    let mut buffer = vec![0; 256 * 1024];
    let mut digest = Sha256::new();
    let mut processed = 0;
    loop {
        if canceled.load(Ordering::Relaxed) {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let count = match image.read(&mut buffer) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            result => result?,
        };
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
        processed += count as u64;
        progress(processed, metadata.len());
    }
    if !format!("{:x}", digest.finalize()).eq_ignore_ascii_case(expected) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The ISO does not match the supplied SHA-256 checksum.",
        ));
    }
    Ok(())
}

/// Uses the supplied publisher keyring as the trust anchor. The signed list is
/// staged once so the bytes used for lookup are the bytes verified by gpgv.
#[cfg(target_os = "linux")]
pub fn signed_iso_checksum(
    image: &Path,
    sums: &Path,
    signature: &Path,
    publisher_keyring: &Path,
    canceled: &AtomicBool,
) -> io::Result<()> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut staged_sums = tempfile::NamedTempFile::new()?;
    let mut staged_signature = tempfile::NamedTempFile::new()?;
    let sums = bounded_read(sums, 4 * 1024 * 1024)?;
    staged_sums.write_all(&sums)?;
    staged_signature.write_all(&bounded_read(signature, 1024 * 1024)?)?;
    let keyring = publisher_keyring.canonicalize()?;
    if !keyring.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose a publisher keyring file.",
        ));
    }
    let home = tempfile::tempdir()?;
    let status = Command::new("/usr/bin/gpgv")
        .arg("--homedir")
        .arg(home.path())
        .arg("--keyring")
        .arg(keyring)
        .arg("--")
        .arg(staged_signature.path())
        .arg(staged_sums.path())
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "The publisher checksum signature could not be verified.",
        ));
    }
    let filename = image
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Choose a named ISO image."))?;
    let sums = std::str::from_utf8(&sums)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let expected = checksum_for(sums, filename)?;
    iso_checksum(image, expected, canceled, |_, _| {})
}

#[cfg(target_os = "linux")]
fn bounded_read(path: &Path, maximum: u64) -> io::Result<Vec<u8>> {
    let mut contents = Vec::new();
    storage::open_regular(path)?
        .take(maximum + 1)
        .read_to_end(&mut contents)?;
    if contents.len() as u64 > maximum {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "A publisher verification file exceeded its size limit.",
        ));
    }
    Ok(contents)
}

#[cfg(any(target_os = "linux", test))]
fn checksum_for<'a>(list: &'a str, basename: &str) -> io::Result<&'a str> {
    let mut found = None;
    for line in list.lines() {
        let Some((hash, name)) = line.split_once(' ') else {
            continue;
        };
        let Some(name) = name.strip_prefix(' ').or_else(|| name.strip_prefix('*')) else {
            continue;
        };
        if name != basename {
            continue;
        }
        if found.is_some() || hash.len() != 64 || !hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "The signed list contains an invalid or ambiguous checksum for the ISO.",
            ));
        }
        found = Some(hash);
    }
    found.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "The ISO filename is absent from the signed checksum list. Use the publisher’s original filename."))
}

/// Restores well-known personal folders within the current Linux user's home.
/// Items without a supported destination remain under a dedicated recovery folder.
#[cfg(target_os = "linux")]
pub fn restore_personal_folders(
    archive: &Path,
    canceled: &AtomicBool,
    progress: impl FnMut(crate::storage::Progress),
) -> io::Result<crate::storage::RestoreReport> {
    use std::ffi::OsStr;
    if unsafe { libc::geteuid() } == 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Restore personal folders as the intended Linux user.",
        ));
    }
    let home = dirs::home_dir().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "The current Linux home folder is unavailable.",
        )
    })?;
    let locations = [
        ("Documents", dirs::document_dir()),
        ("Desktop", dirs::desktop_dir()),
        ("Downloads", dirs::download_dir()),
        ("Music", dirs::audio_dir()),
        ("Pictures", dirs::picture_dir()),
        ("Videos", dirs::video_dir()),
    ];
    crate::storage::restore_with_mapping(archive, &home, canceled, progress, |logical| {
        let mut components = logical.components();
        let Some(root) = components.next() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Missing migration folder.",
            ));
        };
        let remainder = components.as_path();
        if !remainder.as_os_str().is_empty() {
            if let Some((label, configured)) = locations
                .iter()
                .find(|(label, _)| root.as_os_str() == OsStr::new(label))
            {
                let target = configured
                    .as_deref()
                    .and_then(|local| local.strip_prefix(&home).ok())
                    .filter(|local| {
                        local.components().next().is_some_and(|first| {
                            first
                                .as_os_str()
                                .to_str()
                                .is_some_and(|name| !name.starts_with('.'))
                        })
                    });
                let desktop_shortcut = label == &"Desktop"
                    && matches!(
                        remainder
                            .extension()
                            .and_then(OsStr::to_str)
                            .map(str::to_ascii_lowercase)
                            .as_deref(),
                        Some("desktop" | "lnk" | "url")
                    );
                let target = target.or_else(|| {
                    (configured.is_none() && label != &"Desktop").then(|| Path::new(label))
                });
                if let Some(target) = target.filter(|_| {
                    !desktop_shortcut
                        && !remainder.components().any(|part| {
                            part.as_os_str()
                                .to_str()
                                .is_none_or(|segment| segment.starts_with('.'))
                        })
                }) {
                    return Ok(target.join(remainder));
                }
            }
        }
        Ok(Path::new("Sapphire Restored Files").join(logical))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checksum_list_uses_exact_basename_and_rejects_duplicates() {
        let digest = "0123456789abcdef".repeat(4);
        let list = format!("{digest}  copy-test.iso\n{digest} *test.iso\n");
        assert_eq!(checksum_for(&list, "test.iso").unwrap(), digest);
        assert!(checksum_for(&list, "../test.iso").is_err());
        assert!(checksum_for(&format!("{list}{digest}  test.iso\n"), "test.iso").is_err());
    }

    #[test]
    fn iso_checksum_validates_digest_and_supports_cancellation() {
        let fixture = tempfile::tempdir().unwrap();
        let image = fixture.path().join("synthetic.iso");
        std::fs::write(&image, b"synthetic iso payload").unwrap();
        let expected = format!("{:x}", Sha256::digest(b"synthetic iso payload"));
        let cancel = AtomicBool::new(false);
        let mut last_progress = (0, 0);
        iso_checksum(&image, &expected.to_uppercase(), &cancel, |done, total| {
            last_progress = (done, total);
        })
        .unwrap();
        assert_eq!(last_progress, (21, 21));
        assert!(iso_checksum(&image, &"0".repeat(64), &cancel, |_, _| {}).is_err());
        assert!(iso_checksum(&image, "too-short", &cancel, |_, _| {}).is_err());
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            iso_checksum(&image, &expected, &cancel, |_, _| {})
                .unwrap_err()
                .kind(),
            io::ErrorKind::Interrupted
        );
    }
}
