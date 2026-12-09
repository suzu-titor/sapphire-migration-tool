# Changelog

## Unreleased

- Redesigned the desktop UI with an OLED near-black palette (`#0B0B0F` / `#111218` / `#171922` / `#242733`), editorial warm-light mode, WCAG AA contrast verification, refined neo-grotesk/monospace typography hierarchy, adaptive monochrome split-circle branding, regenerated monochrome Windows `.ico`/`VERSIONINFO` resources, filterable application and file review screens, overlap-proof horizontal card headers, bidirectional source/archive overlap checks, and 160ms transitions with OS-aware `Reduce motion` and 0% idle CPU.
- Refreshed synthetic documentation screenshots (`docs/screenshots/*.jpg`) and `README.md` for the OLED redesign, safety guards, `sapphire-media-worker`, and privacy-clean release builds.
- Licensed Sapphire Migration Tool under the GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`).
- Added the isolated `sapphire-media-worker` binary and `media` library module with read-only disk inspection, pre-write ISO SHA-256 verification, pre-write device identity revalidation, system/internal-bus/backup/source disk refusal, dry-run mode, disconnect handling, and mandatory byte-for-byte readback verified on disposable disk images.
- Enabled release symbol stripping (`strip = "symbols"`) and verified zero embedded host paths in release binaries built with `CARGO_ENCODED_RUSTFLAGS` path remapping.
- Fixed Windows physical-disk inventory failing on UEFI systems with null partition access paths, and hardened volume discovery and verbatim path disk matching.
- Added destination warnings in the desktop wizard when selecting the Windows system drive, a completed archive directory, or low-space partial resume targets, and cleared stale state on new scans.
- Added remove buttons and destination-name disambiguation when adding multiple scan folders with matching names.
- Aligned scanner destination validation with the portable archive format and skipped case-colliding destinations during scan instead of failing at backup time.
- Fixed `sapphire-cli backup` rejecting archive destinations whose parent directories do not yet exist, updated stale backup resume receipts without double-counting progress bytes, and hardened ISO checksum and bookmark export reads against links and reparse points.
- Redesigned the desktop wizard around persistent migration stages, refreshed light and dark themes, and a consistent visual hierarchy.
- Added a storage breakdown to migration review and clearer labels for distribution validation, backup destinations, and operation results.
- Added a split-circle logo, a Mocha-inspired purple palette, and a native Windows executable icon.
- Fixed the scan-source picker silently ignoring entire Windows drive roots. Protected system directories and other profiles are still skipped.
- Kept a failed restore on an explicit recovery screen. Changing the archive clears the old destination and requires verification again.
- Added regression coverage for missing sources, long Unicode paths, and Windows drive-root selection.

## 0.1.0 alpha

- Added read-only Windows file and application discovery, file selection, and storage estimates.
- Added versioned directory backups with resumable copy receipts and SHA-256 read-back.
- Added archive verification, conflict-preserving Linux restoration, localized personal-folder mapping and optional encrypted transport.
- Added bookmark conversion, limited desktop personalization, ISO verification and read-only disk inventory for manual media preparation.
