Sapphire 0.1.0-alpha.1 is an experimental Windows x64 preview for evaluation with disposable data.

Download `Sapphire-0.1.0-alpha.1-windows-x64-setup.exe` for a per-user installation. It includes the desktop application, CLI with optional encrypted transport enabled, media inspection worker, AGPL license and documentation. Start Menu integration and uninstall support are included. A desktop shortcut is optional. Administrator elevation is not required.

The portable ZIP contains the same application files and needs no installation. Extract it completely before running `sapphire.exe`.

The setup and application executables are unsigned. Windows may display an unknown publisher or SmartScreen warning. Check the downloaded asset with `Get-FileHash -Algorithm SHA256` and compare it with `SHA256SUMS.txt`.

Physical USB writing is disabled. Sapphire cannot create a bootable USB in this preview. Use a separate installer drive and the distribution's official tools. Backup archives are plaintext directories, with deduplication and no compression. Age encrypted transport is available through the CLI.

Full Windows 10/11 to Ubuntu/Linux Mint installation and recovery, clean Windows VM installation, physical disconnects and hostile concurrent filesystem manipulation remain unverified. Scanner exclusions include reparse points and cloud placeholders. Dependency advisories remain documented in SECURITY.md. This preview is not recommended for real personal-data migration.

The corresponding source is distributed under AGPL-3.0-or-later in the source archives attached automatically to this tagged release. The repository includes Cargo.lock, the Inno Setup script and scripts/build-release.ps1. No history rewriting or code signing is involved.

Verification for this preview passed formatting, Clippy with warnings denied, and 42 native Windows tests. A disposable install directory and separate test AppId on the Windows host passed installed-file hash checks, shortcuts, HKCU uninstall registration, Unicode synthetic backup/verify/restore, desktop window startup, uninstall cleanup and unrelated-file preservation. This is host directory isolation. Clean Windows guest validation remains pending. DLL import inspection found Windows system/UCRT dependencies, and shipped binaries were checked for host profile paths and credential markers.
