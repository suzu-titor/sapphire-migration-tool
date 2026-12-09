use std::{fs, path::Path, process::Command};

fn command(arguments: &[&Path]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_sapphire-cli"));
    command.args(arguments);
    command
}

#[test]
fn recovery_cli_migrates_and_verifies_a_unicode_fixture() -> std::io::Result<()> {
    let fixture = tempfile::tempdir()?;
    let source = fixture.path().join("source");
    let archive = fixture.path().join("archive");
    let destination = fixture.path().join("recovery");
    fs::create_dir(&source)?;
    fs::create_dir(&destination)?;
    let filename = "ملف - café.txt";
    let data = "Sapphire synthetic migration fixture\n";
    fs::write(source.join(filename), data)?;

    let backup = command(&[Path::new("backup"), &source, &archive]).output()?;
    assert!(
        backup.status.success(),
        "{}",
        String::from_utf8_lossy(&backup.stderr)
    );
    let verify = command(&[Path::new("verify"), &archive]).output()?;
    assert!(
        verify.status.success(),
        "{}",
        String::from_utf8_lossy(&verify.stderr)
    );

    let restore = || {
        command(&[Path::new("restore"), &archive, &destination])
            .arg("--approve")
            .output()
    };
    let restored = restore()?;
    assert!(
        restored.status.success(),
        "{}",
        String::from_utf8_lossy(&restored.stderr)
    );
    let target = destination.join("Personal").join(filename);
    assert_eq!(fs::read_to_string(&target)?, data);
    assert!(restore()?.status.success());
    fs::write(&target, "Retain this existing data.")?;
    assert!(!restore()?.status.success());
    assert_eq!(fs::read_to_string(&target)?, "Retain this existing data.");
    assert_eq!(fs::read_to_string(source.join(filename))?, data);
    Ok(())
}

#[test]
fn backup_rejects_a_missing_source_without_creating_an_archive() -> std::io::Result<()> {
    let fixture = tempfile::tempdir()?;
    let source = fixture.path().join("missing");
    let archive = fixture.path().join("archive");

    let output = command(&[Path::new("backup"), &source, &archive]).output()?;

    assert!(!output.status.success());
    assert!(!archive.exists());
    Ok(())
}

#[test]
fn backup_creates_missing_parent_directories_and_rejects_archive_inside_source(
) -> std::io::Result<()> {
    let fixture = tempfile::tempdir()?;
    let source = fixture.path().join("source");
    fs::create_dir(&source)?;
    fs::write(source.join("note.txt"), b"synthetic backup note")?;

    let inside_source = source.join("nested").join("archive");
    let rejected = command(&[Path::new("backup"), &source, &inside_source]).output()?;
    assert!(!rejected.status.success());
    assert!(!source.join("nested").exists());

    let nested_archive = fixture.path().join("new-parent").join("archive");
    let created = command(&[Path::new("backup"), &source, &nested_archive]).output()?;
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    assert!(nested_archive.join("manifest.json").is_file());
    Ok(())
}

#[test]
fn recovery_cli_roundtrips_a_long_unicode_path() -> std::io::Result<()> {
    let fixture = tempfile::tempdir()?;
    let source = fixture.path().join("source");
    let archive = fixture.path().join("archive");
    let destination = fixture.path().join("recovery");
    let directory = "nested-directory-for-a-portable-sapphire-regression";
    let mut relative = std::path::PathBuf::new();
    for _ in 0..5 {
        relative.push(directory);
    }
    relative.push("ملف - café.txt");
    let original = source.join(&relative);
    fs::create_dir_all(original.parent().expect("fixture has a parent"))?;
    fs::create_dir(&destination)?;
    let data = b"Long synthetic migration fixture";
    fs::write(&original, data)?;

    let backup = command(&[Path::new("backup"), &source, &archive]).output()?;
    assert!(
        backup.status.success(),
        "{}",
        String::from_utf8_lossy(&backup.stderr)
    );
    let restore = command(&[Path::new("restore"), &archive, &destination])
        .arg("--approve")
        .output()?;
    assert!(
        restore.status.success(),
        "{}",
        String::from_utf8_lossy(&restore.stderr)
    );
    assert_eq!(fs::read(destination.join("Personal").join(relative))?, data);
    assert_eq!(fs::read(original)?, data);
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn home_restore_uses_localized_folders_in_a_synthetic_home() -> std::io::Result<()> {
    use sapphire_migration::storage::{backup, BackupInput};
    use std::sync::atomic::AtomicBool;
    if unsafe { libc::geteuid() } == 0 {
        return Ok(());
    }

    let fixture = tempfile::tempdir()?;
    let home = fixture.path().join("home");
    let config = home.join(".config");
    fs::create_dir_all(&config)?;
    fs::write(
        config.join("user-dirs.dirs"),
        "XDG_DOCUMENTS_DIR=\"$HOME/Dokumente\"\n",
    )?;
    let source = fixture.path().join("example.txt");
    let archive = fixture.path().join("archive");
    fs::write(&source, b"synthetic data")?;
    backup(
        &archive,
        &[
            BackupInput {
                source: source.clone(),
                relative_path: "Documents/example.txt".into(),
            },
            BackupInput {
                source,
                relative_path: "Desktop/download.lnk".into(),
            },
        ],
        &AtomicBool::new(false),
        |_| {},
    )?;
    let output = command(&[Path::new("restore-home"), &archive])
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", &config)
        .arg("--approve")
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read(home.join("Dokumente/example.txt"))?,
        b"synthetic data"
    );
    assert_eq!(
        fs::read(home.join("Sapphire Restored Files/Desktop/download.lnk"))?,
        b"synthetic data"
    );
    assert!(!home.join("Desktop/download.lnk").exists());
    Ok(())
}
