# Handoff

Latest verified implementation commit: 3045601 (on local `main`, based on `origin/main` `bd86dad` at `https://github.com/suzu-titor/sapphire-migration-tool`).

## Current implementation state

Sapphire is an experimental alpha in active development. Core scanning, classification, storage estimation, versioned SHA-256 verified directory backup/restore, optional age encrypted transport (CLI), Chromium bookmark export, ISO SHA-256 and GPG-signed checksum verification (Linux CLI), read-only Windows disk inventory, an isolated `sapphire-media-worker` binary (`src/media.rs`, `src/media_worker.rs`) verified on disposable disk images, and the Catppuccin-Mocha-inspired dark/light desktop wizard are implemented. Live physical USB raw-sector writing (Win32 volume lock/dismount), official ISO downloading, automatic first-login restore, full browser preferences, and desktop layout reconstruction remain pending disposable VM verification.

## QA audit, bugs discovered and fixed (2026-12-09)

- **Windows UEFI physical-disk inventory crash (`src/volumes.rs`)**: `Get-Partition` emits `$null` `AccessPaths` for partitions without mount points (such as MSR/EFI partitions), causing `ConvertTo-Json` to emit `null` in `access_paths` and failing `serde_json` deserialization into `Vec<String>`. Filtered nulls in PowerShell, passed `-Depth 4`, cast volume label/filesystem/size fields safely, and added defensive deserialization in `Disk`.
- **Verbatim path disk matching (`src/volumes.rs`)**: `disk_containing` failed to match canonicalized `\\?\` paths and bare drive roots (`D:`). Normalized `\\?\` prefixes and exact root boundaries, and added `is_on_system_drive`.
- **Desktop backup destination safety and state hygiene (`src/desktop.rs`)**: Added explicit warnings when selecting a folder on the Windows system drive, when a destination already contains a completed `manifest.json` (disabling duplicate creation), and when resuming a partial archive with low free space. Cleared stale destination/conflict/error state on new scans, session loads, and restore retries.
- **Scan folder collision and removal (`src/desktop.rs`)**: Adding a second folder with the same basename (e.g., `D:\Work` and `E:\Work`) previously dropped it silently. Added automatic destination disambiguation (`Work (2)`), duplicate-source feedback, and per-folder `Remove` buttons.
- **Scanner vs. archive path rules (`src/scanner.rs`, `src/storage.rs`)**: Aligned `scanner::safe_destination` with `storage::is_valid_portable_path`, deduplicated destinations case-insensitively during scan, normalized Windows source deduplication keys, and fixed a Linux-only `clippy::question_mark` warning.
- **CLI backup with new parent directories (`src/cli.rs`)**: `sapphire-cli backup` previously failed with OS error 2 if the archive's parent directory did not exist. Replaced `parent.canonicalize()` with nearest-existing-ancestor resolution while preserving rejection of archives inside the source tree.
- **Resumed backup receipt updates and progress accounting (`src/storage.rs`)**: Updated stale journal receipts atomically when a previously backed-up file changes before resume, and avoided double-counting `processed_bytes` when receipt verification falls back to recopying.
- **Isolated raw-media worker and release path stripping (`src/media.rs`, `src/media_worker.rs`, `tests/media_worker.rs`, `Cargo.toml`)**: Implemented `sapphire-media-worker` with read-only disk inspection (`inspect`), pre-write ISO SHA-256 verification, pre-write device identity revalidation (TOCTOU swap protection), refusal of system disks, non-removable internal buses, backup disks, and source ISO disks, explicit approval + device-bound confirmation token, dry-run mode, mid-write disconnect reporting + recovery, and mandatory byte-for-byte SHA-256 readback verified against disposable fixed-size disk images. Enabled `[profile.release] strip = "symbols"` and verified `0` host user paths in release binaries built with `CARGO_ENCODED_RUSTFLAGS` path remapping.
- **Symlink/reparse hardening (`src/workflow.rs`, `src/bookmarks.rs`)**: Switched `iso_checksum`, `bounded_read`, and `export_bookmarks` to `storage::open_regular`, retried `Interrupted` reads in `iso_checksum`, and handled UTF-8 BOM and omitted optional folder fields in Chromium `Bookmarks` JSON.

## Verified evidence

- **Windows native (`stable-x86_64-pc-windows-gnullvm` + LLVM MinGW linker)**:
  - `cargo fmt --all -- --check`: passed.
  - `cargo clippy --locked --all-targets --all-features -- -D warnings` and `--no-default-features -- -D warnings`: passed.
  - `cargo test --locked --all-targets --all-features`: 30 library unit tests, 1 desktop unit test, 1 isolated media-worker integration test, and 4 CLI integration tests passed (36/36).
  - `cargo test --locked --no-default-features`: 29 library unit tests, 1 media-worker integration test, and 4 CLI integration tests passed (34/34).
  - Clean stripped release build (`[profile.release] strip = "symbols"` + `CARGO_ENCODED_RUSTFLAGS` path remapping): succeeded (`sapphire.exe` 5.44 MiB, `sapphire-cli.exe` 1.73 MiB, `sapphire-media-worker.exe` 1.01 MiB), with `0` host user path strings in all three binaries.
  - Live Windows host read-only checks: `sapphire-media-worker.exe inspect` enumerated the UEFI host system disk cleanly (`system: true`, `bus: SATA`, zero `null` paths) and `sapphire-media-worker.exe write --disk 0 --dry-run` refused it (`Refusing to target a boot or operating-system disk.`); `installed_apps()` returned 183 valid JSON entries; `sapphire-cli` skipped a synthetic Windows directory junction (`ReparsePoint`) and refused silent backup of skipped entries.
  - Live Windows desktop UI (`SAPPHIRE_UI_FIXTURE`): launched cleanly (78.8 MiB working set, 0.000s idle CPU over 2s), resized to compact (`700x520`) and standard (`1100x680`), and passed AccessKit/UIA navigation across Welcome, Permission, Scan, Analysis, Compatibility, Review (save), Choose Linux (button gating + back preservation), Destination (button gating), and Restore.
- **Ubuntu 26.04 in WSL 2 (`stable-x86_64-unknown-linux-gnu`)**:
  - `cargo clippy --locked --no-default-features --features encrypted-transport --all-targets -- -D warnings`: passed.
  - `cargo test --locked --no-default-features --features encrypted-transport --all-targets`: 31 library unit tests, 1 media-worker integration test, and 5 CLI integration tests passed (37/37), including localized `restore-home`, destination symlink preservation, PNG/JPEG wallpaper header validation, disposable media-worker tests, and `age` encrypt/decrypt tampering tests.
  - Cross-platform interchange: 6-file Windows archive (including Unicode `café-日本語-ملف.txt`, 2 MiB binary, nested folder, `.lnk`, Chromium `Bookmarks.json`, PNG) verified and restored under Ubuntu 26.04 with `diff -qr` match and identical SHA-256 hashes.
  - Linux CLI checks: `export-bookmarks` exported valid URLs and filtered `javascript:`; `check-signed-iso` passed with Ed25519 `gpgv` signature and rejected tampered `SHA256SUMS`; `install-apps vlc` dry-run APT simulation succeeded.
- **Earlier baseline checks preserved**: 514-file Windows-to-WSL restore, 1 MiB tmpfs `ENOSPC` recovery, Windows UI 7-file synthetic backup/verify/restore, and reviewed synthetic screenshots in `docs/screenshots/`.

## Security and privacy findings

- Tracked source files, `docs/screenshots/`, and Git history contain no personal usernames, host paths, personal emails, credentials, or tokens.
- Local Windows release binaries built with `[profile.release] strip = "symbols"` and `CARGO_ENCODED_RUSTFLAGS` path remapping contain `0` host user paths (verified on `sapphire.exe`, `sapphire-cli.exe`, and `sapphire-media-worker.exe`).
- Three upstream dependency advisories remain tracked in `SECURITY.md` (`curve25519-dalek` 4.1.3 under optional `encrypted-transport`, and `quick-xml` 0.30.0 via Linux AT-SPI accessibility); a crates.io check on 2026-12-09 confirmed no newer semver-compatible patches exist yet.

## Outstanding tests and known limitations

- Disposable VM end-to-end migration (Windows 10 and Windows 11 clean guests -> Ubuntu 26.04 GNOME and Linux Mint 22.3 Cinnamon full OS install -> Sapphire Restore -> desktop wallpaper/bookmarks/app reinstall verification) has not yet been run (no disposable Windows/Ubuntu/Mint VMs are provisioned on this host; only WSL 2 Ubuntu is available for Linux testing).
- Unexpected physical drive disconnect during backup/restore and raw USB media writing remain untested pending the isolated privileged media worker and disposable VHD/VM harness.
- Known functional limits: scanner skips all Windows reparse points (including OneDrive-backed folders), inventories files rather than empty directories, and desktop wizard creates plaintext archives (encrypted transport is CLI-only).

## GitHub synchronization status

- Configured `origin` to `https://github.com/suzu-titor/sapphire-migration-tool.git` and created local branch `main` tracking `origin/main` (`bd86dad`), preserving prior local `master` history untouched.
- Verified, privacy-reviewed commits (`d368369`, `829097c`, `8b9cc28`, `3045601`, and this documentation update) are pushed via fast-forward to `origin/main` (`https://github.com/suzu-titor/sapphire-migration-tool`). Prebuilt executables are not published.

## Exact next development action

Provision disposable Windows 10/11 and Ubuntu GNOME / Linux Mint Cinnamon VMs to run full end-to-end installation and desktop restoration tests (recording results in `COMPATIBILITY.md`), and wire Win32 volume lock/dismount (`FSCTL_LOCK_VOLUME`/`FSCTL_DISMOUNT_VOLUME`) into `HostPhysicalBackend::open_target` once verified against a disposable VHDX inside a Windows VM.
