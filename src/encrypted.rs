use crate::storage::{
    self, check_cancel, create_directory, ensure_directory, object_path, open_regular, publish,
    sync_parent, validate_manifest, write_json, FileRecord, Manifest, Phase, Progress, MANIFEST,
    MAX_MANIFEST,
};
use age::secrecy::SecretString;
use sha2::{Digest, Sha256};
use std::{
    cell::Cell,
    collections::BTreeMap,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};
use tar::{Archive, Builder, Header};
use tempfile::NamedTempFile;

// Keep the age scrypt resource cost portable across the source and destination machines.
const PASSPHRASE_WORK_FACTOR: u8 = 18;
const MAX_AGE_HEADER: usize = 16 * 1024;

/// Seal a completed plaintext archive to a new passphrase-protected age file.
///
/// The original archive remains on disk. This conversion does not make prior plaintext copies
/// private, and needs space for both the original archive and the new encrypted file.
pub fn seal_archive(
    archive: &Path,
    output: &Path,
    passphrase: String,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> io::Result<()> {
    let passphrase = secret(passphrase)?;
    let root = ensure_directory(archive, false)?;
    let output = new_output(output)?;
    if output.starts_with(&root) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Choose an encrypted output file outside the plaintext archive",
        ));
    }
    let manifest = storage::verify(&root, cancel, &mut progress)?;
    let objects = index_objects(&manifest)?;
    let manifest_bytes = serde_json::to_vec(&manifest).map_err(io::Error::other)?;
    if manifest_bytes.len() as u64 > MAX_MANIFEST {
        return Err(invalid_data("Archive manifest exceeds supported size"));
    }

    let parent = output.parent().expect("validated output parent");
    let mut staged = NamedTempFile::new_in(parent)?;
    let mut recipient = age::scrypt::Recipient::new(passphrase);
    recipient.set_work_factor(PASSPHRASE_WORK_FACTOR);
    let writer =
        age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
            .map_err(io::Error::other)?
            .wrap_output(staged.as_file_mut())
            .map_err(io::Error::other)?;
    let mut tar = Builder::new(writer);
    append_entry(
        &mut tar,
        MANIFEST,
        manifest_bytes.len() as u64,
        manifest_bytes.as_slice(),
    )?;

    let mut state = start(Phase::Backup, objects.len(), &mut progress);
    for (path, record) in objects {
        check_cancel(cancel)?;
        let mut source =
            open_regular(&object_path(&root.join("objects"), &record.sha256))?.take(record.size);
        let mut reader = CheckedReader::new(&mut source, cancel, |bytes| {
            state.processed_bytes = state.processed_bytes.saturating_add(bytes);
            progress(state);
        });
        let written = append_entry(&mut tar, &path, record.size, &mut reader);
        check_cancel(cancel)?;
        written?;
        reader.complete(record)?;
        state.completed_files += 1;
        progress(state);
    }
    tar.into_inner()?.finish()?;
    check_cancel(cancel)?;
    publish(staged, &output)
}

/// Validate an encrypted transport envelope and produce a new plaintext archive directory.
///
/// Only the age ciphertext is read before the passphrase is authenticated. The destination must
/// be new and should be on storage selected for the sensitivity of the plaintext data.
pub fn unseal_archive(
    input: &Path,
    destination: &Path,
    passphrase: String,
    cancel: &AtomicBool,
    mut progress: impl FnMut(Progress),
) -> io::Result<Manifest> {
    check_cancel(cancel)?;
    let passphrase = secret(passphrase)?;
    let target = new_output(destination)?;
    let parent = target.parent().expect("validated destination parent");
    let file = open_regular(input)?;
    let sealed_size = file.metadata()?.len();
    let remaining_header = Rc::new(Cell::new(Some(MAX_AGE_HEADER)));
    let input = HeaderWindow {
        reader: file,
        remaining: Rc::clone(&remaining_header),
    };
    let decryptor = age::Decryptor::new_buffered(io::BufReader::new(input))
        .map_err(|_| invalid_data("Invalid age archive header"))?;
    remaining_header.set(None);
    if !decryptor.is_scrypt() {
        return Err(invalid_data(
            "Expected a passphrase-protected Sapphire age archive",
        ));
    }
    let mut identity = age::scrypt::Identity::new(passphrase);
    identity.set_max_work_factor(PASSPHRASE_WORK_FACTOR);
    let reader = decryptor
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|_| {
            invalid_data("The passphrase is incorrect or the age archive is unreadable")
        })?;

    let mut tar = Archive::new(reader);
    let mut entries = tar.entries()?.raw(true);
    let entry = entries
        .next()
        .transpose()?
        .ok_or_else(|| invalid_data("Archive manifest is missing"))?;
    if !entry.header().entry_type().is_file()
        || entry.path_bytes().as_ref() != MANIFEST.as_bytes()
        || entry.size() > MAX_MANIFEST
    {
        return Err(invalid_data("Invalid Sapphire archive manifest entry"));
    }
    let manifest: Manifest = serde_json::from_reader(entry).map_err(io::Error::other)?;
    validate_manifest(&manifest)?;
    let mut objects = index_objects(&manifest)?;
    let object_bytes = objects.values().try_fold(0_u64, |total, record| {
        total
            .checked_add(record.size)
            .ok_or_else(|| invalid_data("Invalid archive size"))
    })?;
    if object_bytes > sealed_size {
        return Err(invalid_data(
            "Declared backup objects exceed the encrypted file size",
        ));
    }

    let mut builder = tempfile::Builder::new();
    builder.prefix(".sapphire-unseal-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let stage = builder.tempdir_in(parent)?;
    let stage_objects = ensure_directory(&stage.path().join("objects"), true)?;
    let mut state = start(Phase::Restore, objects.len(), &mut progress);
    for entry in entries {
        check_cancel(cancel)?;
        let mut entry = entry?;
        let path = entry.path_bytes();
        let path = std::str::from_utf8(path.as_ref()).map_err(io::Error::other)?;
        let record = objects
            .remove(path)
            .ok_or_else(|| invalid_data("Unexpected or duplicate archive entry"))?;
        if !entry.header().entry_type().is_file() || entry.size() != record.size {
            return Err(invalid_data("Invalid backup object entry"));
        }
        let output = object_path(&stage_objects, &record.sha256);
        let shard = ensure_directory(output.parent().expect("object shard"), true)?;
        let mut staged = NamedTempFile::new_in(&shard)?;
        let mut reader = CheckedReader::new(&mut entry, cancel, |bytes| {
            state.processed_bytes = state.processed_bytes.saturating_add(bytes);
            progress(state);
        });
        let copied = io::copy(&mut reader, staged.as_file_mut());
        check_cancel(cancel)?;
        copied?;
        reader.complete(record)?;
        publish(staged, &output)?;
        state.completed_files += 1;
        progress(state);
    }
    if !objects.is_empty() {
        return Err(invalid_data("Encrypted archive is missing backup objects"));
    }

    // The tar reader consumes its first terminator block. Read the second and then EOF so age
    // authenticates its final chunk and rejects any appended unexpected plaintext.
    finish_transport(tar.into_inner())?;
    write_json(
        stage.path(),
        &stage.path().join(MANIFEST),
        &manifest,
        MAX_MANIFEST,
    )?;
    storage::verify(stage.path(), cancel, &mut progress)?;
    check_cancel(cancel)?;
    create_directory(&target)?;
    let target_objects = target.join("objects");
    fs::rename(stage_objects, &target_objects)?;
    sync_parent(&target_objects)?;
    write_json(&target, &target.join(MANIFEST), &manifest, MAX_MANIFEST)?;
    Ok(manifest)
}

fn index_objects(manifest: &Manifest) -> io::Result<BTreeMap<String, &FileRecord>> {
    let mut objects = BTreeMap::<String, &FileRecord>::new();
    for record in &manifest.files {
        let digest = &record.sha256;
        let path = format!("objects/{}/{}", &digest[..2], digest);
        if let Some(previous) = objects.insert(path, record) {
            if previous.size != record.size {
                return Err(invalid_data("Archive declares inconsistent object lengths"));
            }
        }
    }
    Ok(objects)
}

fn append_entry(
    tar: &mut Builder<impl io::Write>,
    path: &str,
    size: u64,
    reader: impl Read,
) -> io::Result<()> {
    let mut header = Header::new_ustar();
    header.set_entry_type(tar::EntryType::Regular);
    header.set_mode(0o600);
    header.set_size(size);
    tar.append_data(&mut header, path, reader)
}

fn finish_transport(mut reader: impl Read) -> io::Result<()> {
    let mut end = [0; 512];
    reader.read_exact(&mut end)?;
    if end.iter().any(|byte| *byte != 0) || reader.read(&mut [0; 1])? != 0 {
        return Err(invalid_data("Unexpected data after archive terminator"));
    }
    Ok(())
}

fn new_output(path: &Path) -> io::Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    let name = absolute
        .file_name()
        .ok_or_else(|| invalid_data("Missing output name"))?;
    let parent = absolute
        .parent()
        .ok_or_else(|| invalid_data("Missing output parent"))?;
    let output = ensure_directory(parent, false)?.join(name);
    match output.symlink_metadata() {
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Choose a new output path",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(output),
        Err(error) => Err(error),
    }
}

fn secret(passphrase: String) -> io::Result<SecretString> {
    let empty = passphrase.is_empty();
    let secret = SecretString::from(passphrase);
    if empty {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Enter a passphrase",
        ));
    }
    Ok(secret)
}

fn start(phase: Phase, count: usize, progress: &mut impl FnMut(Progress)) -> Progress {
    let state = Progress {
        phase,
        completed_files: 0,
        total_files: count,
        processed_bytes: 0,
    };
    progress(state);
    state
}

fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

struct HeaderWindow<R> {
    reader: R,
    remaining: Rc<Cell<Option<usize>>>,
}

impl<R: Read> Read for HeaderWindow<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let Some(remaining) = self.remaining.get() else {
            return self.reader.read(buffer);
        };
        let length = buffer.len().min(remaining);
        let read = self.reader.read(&mut buffer[..length])?;
        self.remaining.set(Some(remaining - read));
        Ok(read)
    }
}

struct CheckedReader<'a, R, F> {
    reader: R,
    cancel: &'a AtomicBool,
    progress: F,
    hash: Sha256,
    size: u64,
}

impl<'a, R, F> CheckedReader<'a, R, F> {
    fn new(reader: R, cancel: &'a AtomicBool, progress: F) -> Self {
        Self {
            reader,
            cancel,
            progress,
            hash: Sha256::new(),
            size: 0,
        }
    }

    fn complete(self, record: &FileRecord) -> io::Result<()> {
        if self.size != record.size || format!("{:x}", self.hash.finalize()) != record.sha256 {
            return Err(invalid_data("Backup object content verification failed"));
        }
        Ok(())
    }
}

impl<R: Read, F: FnMut(u64)> Read for CheckedReader<'_, R, F> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(io::Error::other("Migration paused"));
        }
        let count = self.reader.read(buffer)?;
        self.hash.update(&buffer[..count]);
        self.size += count as u64;
        (self.progress)(count as u64);
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{backup, restore, BackupInput};

    #[test]
    fn transports_verified_objects_and_rejects_wrong_password_or_tampering() {
        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path();
        let source = root.join("sample.txt");
        let marker = b"sapphire encrypted transport fixture";
        let data = marker.repeat(2000);
        fs::write(&source, &data).unwrap();
        let archive = root.join("archive");
        let input = BackupInput {
            source,
            relative_path: PathBuf::from("Documents/sample.txt"),
        };
        let active = AtomicBool::new(false);
        let manifest = backup(&archive, &[input], &active, |_| {}).unwrap();
        let encrypted = root.join("fixture.age");
        let phrase = || String::from("local test passphrase only");
        seal_archive(&archive, &encrypted, phrase(), &active, |_| {}).unwrap();

        let ciphertext = fs::read(&encrypted).unwrap();
        assert!(ciphertext.starts_with(b"age-encryption.org/v1\n"));
        assert!(!ciphertext
            .windows(marker.len())
            .any(|window| window == marker));
        assert!(archive.join(MANIFEST).is_file());
        let roundtrip = root.join("roundtrip");
        let result = unseal_archive(&encrypted, &roundtrip, phrase(), &active, |_| {}).unwrap();
        assert_eq!(result, manifest);
        let restored = root.join("restored");
        assert_eq!(
            restore(&roundtrip, &restored, &active, |_| {})
                .unwrap()
                .restored,
            1
        );
        assert_eq!(
            fs::read(restored.join("Documents/sample.txt")).unwrap(),
            data
        );

        let rejected = root.join("rejected");
        assert!(unseal_archive(
            &encrypted,
            &rejected,
            "wrong test password".into(),
            &active,
            |_| {}
        )
        .is_err());
        assert!(!rejected.exists());
        let mut corrupted = ciphertext;
        *corrupted.last_mut().unwrap() ^= 1;
        let corrupt_path = root.join("damaged.age");
        fs::write(&corrupt_path, corrupted).unwrap();
        assert!(unseal_archive(&corrupt_path, &rejected, phrase(), &active, |_| {}).is_err());
        assert!(!rejected.exists());
        assert!(fs::read_dir(root).unwrap().all(|entry| {
            !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(".sapphire-unseal-")
        }));
    }
}
