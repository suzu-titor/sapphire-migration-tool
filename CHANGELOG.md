# Changelog

## Unreleased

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
