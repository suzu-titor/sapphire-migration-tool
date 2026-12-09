use sapphire_migration::media::{confirmation_token, WriteReport};
use sha2::{Digest, Sha256};
use std::{fs, path::PathBuf, process::Command};

fn worker() -> Command {
    Command::new(env!("CARGO_BIN_EXE_sapphire-media-worker"))
}

#[test]
fn isolated_media_worker_validates_writes_and_reads_back_disposable_image() -> std::io::Result<()> {
    let fixture = tempfile::tempdir()?;
    let iso = fixture.path().join("ubuntu-test.iso");
    let vdisk = fixture.path().join("disposable-usb.img");
    let payload: Vec<u8> = (0..6144).map(|i| ((i * 29 + 7) % 256) as u8).collect();
    fs::write(&iso, &payload)?;
    fs::write(&vdisk, vec![0u8; 16384])?;
    let sha = format!("{:x}", Sha256::digest(&payload));
    let expected_token = confirmation_token(&sapphire_migration::media::DeviceIdentity {
        number: 2,
        device_path: PathBuf::from(&vdisk),
        model: "Disposable USB".into(),
        serial: "SN-TEST".into(),
        bus: "FileBackedVirtual".into(),
        capacity_bytes: 16384,
        system: false,
        access_paths: Vec::new(),
    });

    // 1. Refuses without --approve and valid confirmation token
    let refused = worker()
        .args([
            "write",
            "--image",
            iso.to_str().unwrap(),
            "--sha256",
            &sha,
            "--disk",
            "2",
            "--expected-model",
            "Disposable USB",
            "--expected-serial",
            "SN-TEST",
            "--expected-bus",
            "FileBackedVirtual",
            "--expected-capacity",
            "16384",
            "--disposable-image",
            vdisk.to_str().unwrap(),
        ])
        .output()?;
    assert!(!refused.status.success());
    assert!(fs::read(&vdisk)?.iter().all(|&b| b == 0));

    // 2. Refuses backup disk even with --approve and valid confirmation token
    let refused_backup = worker()
        .args([
            "write",
            "--image",
            iso.to_str().unwrap(),
            "--sha256",
            &sha,
            "--disk",
            "2",
            "--expected-model",
            "Disposable USB",
            "--expected-serial",
            "SN-TEST",
            "--expected-bus",
            "FileBackedVirtual",
            "--expected-capacity",
            "16384",
            "--backup-disk",
            "2",
            "--confirm",
            &expected_token,
            "--approve",
            "--disposable-image",
            vdisk.to_str().unwrap(),
        ])
        .output()?;
    assert!(!refused_backup.status.success());
    assert!(fs::read(&vdisk)?.iter().all(|&b| b == 0));

    // 3. Dry run succeeds without writing
    let dry = worker()
        .args([
            "write",
            "--image",
            iso.to_str().unwrap(),
            "--sha256",
            &sha,
            "--disk",
            "2",
            "--expected-model",
            "Disposable USB",
            "--expected-serial",
            "SN-TEST",
            "--expected-bus",
            "FileBackedVirtual",
            "--expected-capacity",
            "16384",
            "--dry-run",
            "--disposable-image",
            vdisk.to_str().unwrap(),
        ])
        .output()?;
    assert!(
        dry.status.success(),
        "{}",
        String::from_utf8_lossy(&dry.stderr)
    );
    let dry_report: WriteReport = serde_json::from_slice(&dry.stdout).unwrap();
    assert!(dry_report.dry_run);
    assert_eq!(dry_report.bytes_written, 0);
    assert!(fs::read(&vdisk)?.iter().all(|&b| b == 0));

    // 4. Approved write with matching token writes and verifies byte-for-byte
    let written = worker()
        .args([
            "write",
            "--image",
            iso.to_str().unwrap(),
            "--sha256",
            &sha,
            "--disk",
            "2",
            "--expected-model",
            "Disposable USB",
            "--expected-serial",
            "SN-TEST",
            "--expected-bus",
            "FileBackedVirtual",
            "--expected-capacity",
            "16384",
            "--confirm",
            &expected_token,
            "--approve",
            "--disposable-image",
            vdisk.to_str().unwrap(),
        ])
        .output()?;
    assert!(
        written.status.success(),
        "{}",
        String::from_utf8_lossy(&written.stderr)
    );
    let report: WriteReport = serde_json::from_slice(&written.stdout).unwrap();
    assert!(!report.dry_run);
    assert!(report.readback_verified);
    assert_eq!(report.bytes_written, payload.len() as u64);
    assert_eq!(&fs::read(&vdisk)?[..payload.len()], payload.as_slice());
    Ok(())
}
