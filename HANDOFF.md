# Handoff

Latest verified implementation commit: 829097c (on local `main`, based on `origin/main` `bd86dad` at `https://github.com/suzu-titor/sapphire-migration-tool`).

## Current implementation state

Sapphire is an experimental alpha in active development. Core scanning, classification, storage estimation, versioned SHA-256 verified directory backup/restore, optional age encrypted transport (CLI), Chromium bookmark export, ISO SHA-256 and GPG-signed checksum verification (Linux CLI), read-only Windows disk inventory, and the Catppuccin-Mocha-inspired dark/light desktop wizard are implemented. Automated raw USB flashing, official ISO downloading, automatic first-login restore, full browser preferences, and desktop layout reconstruction are not yet implemented.

## QA audit, bugs discovered and fixed (2026-12-09)

- **Windows UEFI physical-disk inventory crash (`src/volumes.rs`)**: `Get-Partition` emits `$null` `AccessPaths` for partitions without mount points (such as MSR/EFI partitions), causing `ConvertTo-Json` to emit `null` in `access_paths` and failing `serde_json` deserialization into `Vec<String>`. Filtered nulls in PowerShell, passed `-Depth 4`, cast volume label/filesystem/size fields safely, and added defensive deserialization in `Disk`.
- **Verbatim path disk matching (`src/volumes.rs`)**: `disk_containing` failed to match canonicalized `\\?\` paths and bare drive roots (`D:`). Normalized `\\?\` prefixes and exact root boundaries, and added `is_on_system_drive`.
- **Desktop backup destination safety and state hygiene (`src/desktop.rs`)**: Added explicit warnings when selecting a folder on the Windows system drive, when a destination already contains a completed `manifest.json` (disabling duplicate creation), and when resuming a partial archive with low free space. Cleared stale destination/conflict/error state on new scans, session loads, and restore retries.
- **Scan folder collision and removal (`src/desktop.rs`)**: Adding a second folder with the same basename (e.g., `D:\Work` and `E:\Work`) previously dropped it silently. Added automatic destination disambiguation (`Work (2)`), duplicate-source feedback, and per-folder `Remove` buttons.
- **Scanner vs. archive path rules (`src/scanner.rs`, `src/storage.rs`)**: Aligned `scanner::safe_destination` with `storage::is_valid_portable_path`, deduplicated destinations case-insensitively during scan, normalized Windows source deduplication keys, and fixed a Linux-only `clippy::question_mark` warning.
- **CLI backup with new parent directories (`src/cli.rs`)**: `sapphire-cli backup` previously failed with OS error 2 if the archive's parent directory did not exist. Replaced `parent.canonicalize()` with nearest-existing-ancestor resolution while preserving rejection of archives inside the source tree.
- **Resumed backup receipt updates and progress accounting (`src/storage.rs`)**: Updated stale journal receipts atomically when a previously backed-up file changes before resume, and avoided double-counting `processed_bytes` when receipt verification falls back to recopying.
- **Symlink/reparse hardening (`src/workflow.rs`, `src/bookmarks.rs`)**: Switched `iso_checksum`, `bounded_read`, and `export_bookmarks` to `storage::open_regular`, retried `Interrupted` reads in `iso_checksum`, and handled UTF-8 BOM and omitted optional folder fields in Chromium `Bookmarks` JSON.

## Verified evidence

- **Windows native (`stable-x86_64-pc-windows-gnullvm` + LLVM MinGW linker)**:
  - `cargo fmt --all -- --check`: passed.
  - `cargo clippy --locked --all-targets --all-features -- -D warnings` and `--no-default-features -- -D warnings`: passed.
  - `cargo test --locked --all-targets --all-features`: 25 library unit tests, 1 desktop unit test, and 4 CLI integration tests passed (30/30).
  - `cargo test --locked --no-default-features`: 21 library unit tests and 4 CLI integration tests passed (25/25).
  - `cargo build --locked --all-features` and `cargo build --release --locked --all-features`: succeeded.
  - Live Windows host read-only checks: fixed `physical_disks()` PowerShell query returned `FIXED_DISKS_HAS_NULL=False` (1 system disk, 4 access paths, valid JSON); `installed_apps()` returned 183 valid JSON entries; `sapphire-cli` skipped a synthetic Windows directory junction (`ReparsePoint`) and refused silent backup of skipped entries.
  - Live Windows desktop UI (`SAPPHIRE_UI_FIXTURE`): launched cleanly (78.8 MiB working set, 0.000s idle CPU over 2s), resized to compact (`700x520`) and standard (`1100x680`), and passed AccessKit/UIA navigation across Welcome, Permission, Scan, Analysis, Compatibility, Review (save), Choose Linux (button gating + back preservation), Destination (button gating), and Restore.
- **Ubuntu 26.04 in WSL 2 (`stable-x86_64-unknown-linux-gnu`)**:
  - `cargo clippy --locked --no-default-features --features encrypted-transport --all-targets -- -D warnings`: passed.
  - `cargo test --locked --no-default-features --features encrypted-transport --all-targets`: 23 library unit tests and 5 CLI integration tests passed (28/28), including localized `restore-home`, destination symlink preservation, PNG/JPEG wallpaper header validation, and `age` encrypt/decrypt tampering tests.
  - Cross-platform interchange: 6-file Windows archive (including Unicode `café-日本語-ملف.txt`, 2 MiB binary, nested folder, `.lnk`, Chromium `Bookmarks.json`, PNG) verified and restored under Ubuntu 26.04 with `diff -qr` match and identical SHA-256 hashes.
  - Linux CLI checks: `export-bookmarks` exported valid URLs and filtered `javascript:`; `check-signed-iso` passed with Ed25519 `gpgv` signature and rejected tampered `SHA256SUMS`; `install-apps vlc` dry-run APT simulation succeeded.
- **Earlier baseline checks preserved**: 514-file Windows-to-WSL restore, 1 MiB tmpfs `ENOSPC` recovery, Windows UI 7-file synthetic backup/verify/restore, and reviewed synthetic screenshots in `docs/screenshots/`.

## Security and privacy findings

- Tracked source files, `docs/screenshots/`, and Git history contain no personal usernames, host paths, personal emails, credentials, or tokens.
- Local Windows release binaries built with default Rust flags embed local host/Cargo registry paths in binary strings (recorded in `SECURITY.md`); do not publish prebuilt binaries until built with symbol stripping and `--remap-path-prefix`.
- Three upstream dependency advisories remain tracked in `SECURITY.md` (`curve25519-dalek` 4.1.3 under optional `encrypted-transport`, and `quick-xml` 0.30.0 via Linux AT-SPI accessibility).

## Outstanding tests and known limitations

- Disposable VM end-to-end migration (Windows 10 and Windows 11 clean guests -> Ubuntu 26.04 GNOME and Linux Mint 22.3 Cinnamon full OS install -> Sapphire Restore -> desktop wallpaper/bookmarks/app reinstall verification) has not yet been run (no disposable Windows/Ubuntu/Mint VMs are provisioned on this host; only WSL 2 Ubuntu is available for Linux testing).
- Unexpected physical drive disconnect during backup/restore and raw USB media writing remain untested pending the isolated privileged media worker and disposable VHD/VM harness.
- Known functional limits: scanner skips all Windows reparse points (including OneDrive-backed folders), inventories files rather than empty directories, and desktop wizard creates plaintext archives (encrypted transport is CLI-only).

## GitHub synchronization status

- Configured `origin` to `https://github.com/suzu-titor/sapphire-migration-tool.git` and created local branch `main` tracking `origin/main` (`bd86dad`), preserving prior local `master` history untouched.
- Verified, privacy-reviewed commits (`d368369`, `829097c`, and this documentation update) are committed locally on `main` and ready for a fast-forward `git push -u origin main`. Push was blocked because no non-interactive GitHub credentials are currently signed in (`gh auth status` reports not logged in, and Git Credential Manager requires interactive sign-in). Prebuilt executables are not published.

## Exact next development action

Provision disposable Windows 10/11 and Ubuntu GNOME / Linux Mint Cinnamon VMs to run full end-to-end installation and desktop restoration tests (including live GNOME/Cinnamon wallpaper setting and APT package installation), and implement the isolated privileged raw-media writer with pre-write device identity revalidation tested against disposable VHDs before enabling automated USB flashing.
