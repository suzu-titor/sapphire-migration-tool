# Architecture

The Rust library keeps discovery, compatibility analysis, storage and workflow orchestration independent from both the desktop wizard and the recovery CLI. The GUI executes blocking work on a worker thread and consumes progress events. Scans are local and read-only. The archive verification operation reads stored content and compares SHA-256 hashes.

## Desktop toolkit

eframe/egui provides a Rust-native window with a shared Windows and Linux renderer, DPI scaling and an AccessKit integration. An OpenGL backend avoids a separate web runtime. The toolkit is dual-licensed under MIT and Apache-2.0. Pin dependencies for repeatable builds and test native windowing and assistive technology before release. Slint is a credible declarative option with accessibility support and additional licensing terms. Tauri depends on platform webviews. Iced offers a Rust-native view model and would require separate accessibility evaluation.

## Distribution media

The CLI streams an existing ISO through SHA-256 using a checksum authenticated separately by the operator. The installer runs through the official distribution workflow. An isolated worker binary (`sapphire-media-worker`, backed by `src/media.rs`) performs read-only disk inspection (`inspect`), pre-write ISO SHA-256 verification, pre-write device identity revalidation, system/internal-bus/backup/source disk refusal, dry-run validation, disconnect error reporting, and mandatory byte-for-byte readback against disposable disk images. Live physical USB raw writing remains gated pending disposable Windows VM verification of Win32 volume lock/dismount IOCTLs.

## Migration archive v1

The archive is a directory. The commit record is `manifest.json` with integer `version`, a `files` array and an optional application inventory in `metadata`. File records contain a slash-separated `relative_path`, `size` in bytes, a lowercase SHA-256 `sha256` and an optional `modified` timestamp with Unix seconds and nanoseconds. Each object is stored at `objects/<first-two-hex-digits>/<full-sha256>`. Paths are portable UTF-8 and are validated before restore. Archive metadata supplies context and is never executed.

The local `journal/` directory holds copy receipts. The writer verifies both the source and any reused stored objects on resume. Restore validates committed data first and publishes individual files without overwriting an existing file. Retry the same restore to recognize files whose contents already match.

The optional age feature seals a committed archive into a separate authenticated transport file. Opening it stages and verifies a new directory archive before publication. Source and staged plaintext remain part of the operator’s storage plan.

Physical-disk inspection uses Windows Storage cmdlets for drive identity and mount paths. The physical inventory informs the manual installation workflow. Record selected backup and installer devices independently when validating a future writer. [Disk inventory](https://learn.microsoft.com/en-us/powershell/module/storage/get-disk?view=windowsserver2025-ps) · [Partition inventory](https://learn.microsoft.com/en-us/powershell/module/storage/get-partition?view=windowsserver2025-ps)
