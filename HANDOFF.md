# Handoff

Latest verified implementation commit: 46ad9a7.

## Verified evidence

- Native Windows all-target, all-feature tests passed with stable Rust and the LLVM MinGW linker. The suite covered 18 unit tests and one CLI integration test. The host MSVC installation did not include the linker.
- The final Ubuntu WSL desktop build passed 19 library and two integration tests. The headless encrypted-transport suite also passed 19 library and two integration tests.

- The Windows development build launched, and its AccessKit tree exposed the welcome, scan consent and restore controls. Both windowed and maximized layouts rendered.
- A Windows-created archive with 514 synthetic files restored under Ubuntu 26.04.1 in WSL. All restored file contents matched the source, including Unicode names and an 8 MiB binary.
- Headless Clippy passed with warnings treated as errors. A temporary signing key verified a synthetic ISO checksum list with `gpgv`. Edited checksums failed signature verification.
- Linux feature tests covered wrong passwords, tampered ciphertext, resumable copy and restore, path validation, corruption, and conflicts. A separate terminal test verified the optional transport prompts without echoing the test passphrase and confirmed that the original archive remained available.

## Current release gates

An isolated raw-media writer, real Windows 10 and 11 guest scans, and full Ubuntu GNOME and Linux Mint Cinnamon installation and restoration runs are pending. Installed desktop compatibility awaits disposable guest tests. The dependency audit and the current mitigations are recorded in SECURITY.md.

## Exact next implementation action

Implement the privileged media worker with read-only device identification that is revalidated immediately before writing. Add a mock or disposable VHD test for system-disk and backup-disk refusal, disconnect recovery, and byte-for-byte readback. Then run the complete installation and restore flow with disposable Windows 10 and 11 sources and both Linux targets.

## Purple desktop and publication candidate

- The Windows desktop uses the split-circle Sapphire identity and a purple default theme. The Windows executable includes seven icon sizes. The SVG, PNGs, ICO and regeneration script are in `assets/`.
- Drive roots selected on the scan screen now have an explicit destination label. A disposable Windows drive mapping found the fixture project file and skipped the two protected top-level directories. Backup destination selection has a separate explanation.
- The Windows all-feature suite passed 19 library and three integration tests. Ubuntu WSL passed 18 library and four integration tests with the headless configuration. These suites cover storage estimates, application classification, Steam rules, archives, cancellation, conflicts, corruption, Unicode and long paths.
- A nine-file Windows archive restored in Ubuntu WSL with identical contents and paths. A disposable 1 MiB tmpfs produced ENOSPC, left the source hash intact and did not publish a manifest. After freeing the simulated volume, retry produced a verified archive.
- The Windows UI created, verified and restored a seven-file synthetic archive. The restore hashes matched the manifest. The review correctly kept a game save while excluding the downloadable application and game. The desktop screen captures in `docs/screenshots/` show no account data, filenames, drive serials or local paths. Debug-only fixture windows are labeled Synthetic QA.
- The refreshed lockfile check found the three previously recorded dependency advisories. Follow SECURITY.md for their build-path conditions and remediation.
- Windows all-feature and Ubuntu WSL headless release builds succeeded. Formatting and native Clippy with warnings denied passed. The release EXE contained seven icon sizes and an icon group.
- Publication targets a clean public alpha snapshot of reviewed source and assets. The GitHub CLI device authorization expired. Resume with a fresh signed-in CLI session, then create the public repository, push the clean snapshot and verify its remote commit.

Next release action is to run the full installer and recovery sequence in disposable Windows and Linux VMs. Keep raw USB preparation gated on device revalidation and disposable-media tests.
