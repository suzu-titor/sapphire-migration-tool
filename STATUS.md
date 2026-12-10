# Status

Sapphire is an alpha in active development.

Windows preview packaging uses `installer/sapphire.iss` and `scripts/build-release.ps1` for a per-user x64 setup, optional desktop shortcut, uninstall support, portable ZIP and SHA-256 checksums. Physical USB writing remains disabled. See HANDOFF.md for packaging verification and outstanding clean Windows guest validation.

| Area | Implemented |
| --- | --- |
| Desktop | OLED dark (`#0B0B0F` / `#111218` / `#171922`) and editorial light themes, adaptive monochrome split-circle identity, persistent stage navigation, subtle transitions with `Reduce motion`, scan consent, filterable application and file review, verified backup, and conflict-aware restore. A completed scan and selections can be saved locally. |
| Discovery | Standard Windows personal folders, current-user app and Store inventory, common Chromium-family bookmarks, common Steam folders and conventional projects and saves. |
| Analysis | Deterministic categorization, publisher-aware application guidance, logical bytes and target allocation estimates. |
| Backup | Local versioned directory archive, resumable copy receipts, safe publication, timestamps and SHA-256 read-back. |
| Encrypted transport | Optional age seal and unseal for a committed plaintext archive, with authentication before publication. |
| Restore | Verified content, preservation of conflicting files, generic recovery directory and optional Linux personal-folder mapping. |
| Media | Existing ISO checksums, signed checksum verification in the Linux CLI, Windows physical-disk inventory, and an isolated `sapphire-media-worker` binary with pre-write device revalidation, system/backup/internal-bus disk refusal, dry-run validation, and byte-for-byte readback verified on disposable disk images. Live physical USB raw writing remains gated on disposable VM IOCTL testing. |
| Personalization | Bookmark HTML conversion, limited GNOME and Cinnamon wallpaper command and allowlisted APT preview or approved installation. |

## Limits

The scanner reports inaccessible and offline entries. It skips all Windows reparse points, which can include available OneDrive data, and inventories files rather than empty directory trees. Deterministic compatibility entries offer installation guidance and do not certify individual titles. Drive discovery shows Windows fixed and removable volumes, with conservative filesystem capacity planning. Disk health is limited to reported Windows storage status. Automatic first-login restore, full browser preferences, desktop layout migration and raw USB preparation are pending.

An explicit Windows drive-root selection adds eligible folders to the scan. System folders, other user profiles, hidden top-level entries, reparse points and offline files remain excluded. Added folders with colliding basenames are disambiguated automatically and can be removed before scanning. Backup storage selection applies to the destination only and warns if the chosen folder is on the Windows system drive or already contains a completed manifest.

The Windows 10/11 to Ubuntu and Linux Mint installer and desktop workflows require disposable VM verification. See HANDOFF.md for the latest checks.
