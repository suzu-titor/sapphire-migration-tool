<p align="center"><img src="assets/logo-128.png" width="72" height="72" alt="Sapphire split-circle mark"></p>
<h1 align="center">Sapphire Migration Tool</h1>
<p align="center">Plan a Windows-to-Linux move, create a SHA-256 verified local backup, and restore your files safely.</p>

<p align="center">
  <a href="STATUS.md"><img alt="Status: Experimental alpha" src="https://img.shields.io/badge/status-experimental_alpha-7C8EFF?style=flat-square"></a>
  <a href="Cargo.toml"><img alt="Built with Rust" src="https://img.shields.io/badge/built_with-Rust-171922?style=flat-square&amp;logo=rust"></a>
  <a href="LICENSE"><img alt="License: AGPL-3.0-or-later" src="https://img.shields.io/badge/license-AGPL--3.0--or--later-242733?style=flat-square"></a>
  <a href="#build-and-launch"><img alt="Build from source" src="https://img.shields.io/badge/build-from_source-171922?style=flat-square"></a>
  <a href="https://github.com/suzu-titor/sapphire-migration-tool/issues"><img alt="Report an issue on GitHub" src="https://img.shields.io/badge/GitHub-report_an_issue-171922?style=flat-square&amp;logo=github"></a>
</p>

**Experimental alpha. Use disposable data for testing.** Full Windows-to-Ubuntu and Windows-to-Linux Mint installation and first-boot workflows still require end-to-end validation in disposable virtual machines.

**[Download the Windows x64 installer](https://github.com/suzu-titor/sapphire-migration-tool/releases/download/v0.1.0-alpha.1/Sapphire-0.1.0-alpha.1-windows-x64-setup.exe)** · [Portable ZIP, checksums and release notes](https://github.com/suzu-titor/sapphire-migration-tool/releases/tag/v0.1.0-alpha.1)

The experimental preview installs for your Windows user and includes uninstall support. The desktop shortcut is optional. The installer and binaries are unsigned, so Windows may show an unknown publisher or SmartScreen warning. Verify the download against `SHA256SUMS.txt` on the release page. Physical USB flashing remains disabled. Use separate backup and installer drives and disposable data during evaluation.

![Sapphire desktop wizard on Windows](docs/screenshots/welcome.jpg)

<p align="center">
  <a href="#highlights">Highlights</a> ·
  <a href="#migration-workflow">Migration workflow</a> ·
  <a href="#build-and-launch">Build and launch</a> ·
  <a href="#command-line-and-media-worker">CLI &amp; media worker</a> ·
  <a href="#restore-after-the-linux-installation">Restore on Linux</a> ·
  <a href="#optional-encrypted-transport">Encrypted transport</a> ·
  <a href="SECURITY.md">Security</a> ·
  <a href="CHANGELOG.md">Changelog</a>
</p>

## Highlights

- **OLED dark & editorial light interface.** Designed around a deep near-black OLED palette (`#0B0B0F` background, `#111218` stage rail, `#171922` elevated surfaces, `#242733` hairline dividers, and `#7C8EFF` restrained accents) paired with a warm editorial light theme, WCAG AA contrast verification, structured neo-grotesk and monospace typography, and an adaptive monochrome split-circle mark.
- **Lightweight native desktop app.** Pure Rust desktop binary (`~5.6 MiB` stripped Windows release) with no Electron or embedded browser runtime. Subtle 160 ms transitions settle cleanly to `0%` idle CPU, honor OS client-area animation settings automatically, and can be disabled anytime via the **Reduce motion** setting.
- **Smart exclusions with preserved user data.** Separates personal files, media, projects, portable settings, Chromium-family bookmarks, and local game saves/mods from redownloadable Windows application binaries, caches, and Steam game installations. Includes instant search and status filters across detected applications and individual files, plus local scan session save and resume.
- **Layered data-loss safeguards.** Performs strictly read-only source scans (skipping Windows system paths, other profiles, links, reparse points, and cloud-only placeholders), blocks bidirectional source/archive folder overlap, warns on Windows system-drive or FAT32 `>4 GiB` backup targets, resumes interrupted transfers via atomic copy receipts, verifies every archived file with SHA-256 readback, and never overwrites conflicting files during restoration.
- **100% local execution.** Runs completely offline with zero accounts, cloud uploads, telemetry, or external AI classification.

## Migration workflow

1. **Scan on Windows.** Sapphire inspects standard personal folders, installed application metadata, and common bookmark and save paths. Use **Add a drive or folder…** on the scan scope screen to include folders or whole secondary drives (colliding folder names are disambiguated automatically and individual additions can be removed before scanning). Opt in to Steam library discovery if needed.
2. **Review applications and files.** Filter detected Windows applications by Linux availability (`Native`, `Package`, `Flatpak`, `Official`, `Web app`, `Alternative`, `Wine unverified`), search or toggle individual files and categories, inspect conservative target-filesystem storage estimates, and save your migration plan locally to resume later.
3. **Choose Linux.** Compare **Ubuntu Desktop** (`26.04 LTS · GNOME`) and **Linux Mint Cinnamon** (`22.3 · Cinnamon`) hardware requirements and official installation documentation.
4. **Back up and verify on a separate drive.** Choose an external migration drive. Sapphire blocks destinations that overlap scanned source trees, warns if the folder sits on the Windows system drive or already holds a completed manifest, deduplicates identical payloads by SHA-256 digest, resumes interrupted copies, and performs full cryptographic readback verification before committing `manifest.json`.
5. **Prepare installation media & restore on Linux.** Verify your downloaded Linux ISO against its SHA-256 digest, inspect physical disk roles (`System`, `Migration backup`, `Connected storage`) so your backup drive stays untouched, install Linux from a separate USB drive, and run Sapphire on Linux to verify the archive, restore personal files without overwriting existing work, and export restored Chromium bookmarks to standard HTML.

Additional interface previews (captured with synthetic data): [Linux distribution selection](docs/screenshots/choose-linux.jpg) · [Archive verified & media preparation](docs/screenshots/archive-verified.jpg) · [Restoration complete](docs/screenshots/restore-complete.jpg).

## Build and launch

To package Windows x64, install stable Rust, its Windows linker/toolchain and [Inno Setup](https://jrsoftware.org/isinfo.php). Run `./scripts/build-release.ps1 -Iscc 'path/to/ISCC.exe'`. The script builds all three binaries with encrypted CLI transport enabled, strips local build paths, creates the per-user setup and portable ZIP in `dist/`, and writes `SHA256SUMS.txt`. It uses the committed Cargo lockfile. Set `-Toolchain stable-x86_64-pc-windows-gnullvm` with LLVM MinGW on PATH when using that toolchain. Run `./scripts/test-installer.ps1 -Iscc 'path/to/ISCC.exe'` to exercise a disposable installation directory with a separate test AppId. This test runs on the current Windows host. Clean Windows VM validation remains pending. The corresponding AGPL source and build scripts are available from the release tag and GitHub's source archives.

Build with a current stable Rust toolchain. On Windows, Sapphire supports both the MSVC C++ build tools (`stable-x86_64-pc-windows-msvc`) and LLVM-MinGW (`stable-x86_64-pc-windows-gnullvm`) and embeds a 7-size monochrome `.ico` plus Win32 `VERSIONINFO` metadata. On Linux, the graphical desktop wizard requires an active X11/Wayland session with OpenGL and an XDG desktop portal for native file dialogs; `sapphire-cli` builds without desktop GUI dependencies.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo build --release --locked --all-features
```

Launch the desktop wizard directly during development with:

```sh
cargo run --locked --bin sapphire
```

### Privacy-clean release builds

`[profile.release]` enables symbol stripping (`strip = "symbols"`). To ensure compiled binaries also remap local Cargo registry and workspace source prefixes (producing zero embedded host user paths, even when paths contain spaces), set `CARGO_ENCODED_RUSTFLAGS` (`0x1F`-separated) before building `--release`:

```powershell
# Windows PowerShell
$sep = [char]0x1F
$env:CARGO_ENCODED_RUSTFLAGS = @(
  "--remap-path-prefix=$env:USERPROFILE\.cargo\registry\src=/cargo-registry",
  "--remap-path-prefix=$((Get-Location).Path)=/sapphire",
  "--remap-path-prefix=$env:USERPROFILE=/user"
) -join $sep
cargo build --release --locked --all-features
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for synthetic test fixture rules.

## Command-line and media worker

### `sapphire-cli`

`sapphire-cli` provides headless scanning, backup, verification, restoration, ISO integrity checks, bookmark HTML export, and post-install Linux helpers:

```text
cargo run --locked --no-default-features --bin sapphire-cli -- --help

sapphire-cli scan <source-directory>
sapphire-cli backup <source-directory> <archive-directory>
sapphire-cli verify <archive-directory>
sapphire-cli restore <archive-directory> <existing-restore-directory> --approve
sapphire-cli restore-home <archive-directory> --approve
sapphire-cli check-iso <image.iso> <sha256>
sapphire-cli check-signed-iso <image.iso> <checksums> <signature> <trusted-publisher-keyring>
sapphire-cli export-bookmarks <restored-Bookmarks-file> <output.html>
sapphire-cli install-apps vlc
sapphire-cli install-apps vlc --approve
sapphire-cli set-wallpaper <restored-png-or-jpeg> --approve
```

- Always authenticate the publisher checksum list independently before checking an ISO, following the official verification guides for [Ubuntu](https://documentation.ubuntu.com/security/software-integrity/image-verification/) or [Linux Mint](https://linuxmint-installation-guide.readthedocs.io/en/latest/verify.html).
- On Linux, `check-signed-iso` uses `gpgv` against a publisher keyring you obtain and verify independently.
- `install-apps` restricts package names to Sapphire’s curated allowlist against your configured APT repositories and runs in dry-run simulation mode unless `--approve` is passed.
- `export-bookmarks` converts restored Chromium, Chrome, Edge, or Brave `Bookmarks` JSON files into standard Netscape Bookmark HTML while filtering unsafe non-web URL schemes.

### `sapphire-media-worker`

`sapphire-media-worker` isolates physical disk inspection and guarded installation-media validation into a standalone binary:

```text
sapphire-media-worker inspect
sapphire-media-worker write \
  --image <verified.iso> \
  --sha256 <expected-sha256> \
  --disk <disk-number> \
  --expected-model "<model>" \
  --expected-bus "<bus>" \
  --expected-capacity <bytes> \
  --dry-run
```

Before any write, the worker verifies the ISO SHA-256 digest, re-enumerates hardware to prevent TOCTOU device-swap mismatches, refuses boot/system disks, non-removable internal buses, backup archive disks, and disks holding the source ISO, requires `--approve` plus an exact device-bound confirmation token (`WRITE DISK <n> <serial-or-model>`), and enforces byte-for-byte SHA-256 readback verification (tested against `--disposable-image` virtual disk targets). Live physical USB raw-sector writing on Windows remains intentionally gated until disposable-VM volume lock and dismount (`FSCTL_LOCK_VOLUME` / `FSCTL_DISMOUNT_VOLUME`) validation is complete; prepare physical installer USBs with your distribution’s official guide in the meantime.

## Restore after the Linux installation

Build the Linux binaries on a compatible Linux environment with `cargo build --release --locked` and store `sapphire` and `sapphire-cli` alongside your separate migration backup drive (never on the USB drive being flashed with the Linux installer, and keep the backup drive unplugged while running the OS installer).

After booting into your new Linux installation:

1. Copy `sapphire` and `sapphire-cli` into your home directory and mark them executable with `chmod u+x sapphire sapphire-cli`.
2. Launch `./sapphire` and select **Restore from backup**.
3. Select and verify your archive directory. By default, Sapphire restores into a dedicated **Sapphire Restored Files** folder so you can inspect everything safely first; once verified, you can also opt to map personal categories directly into your localized Linux home directories (equivalent to `sapphire-cli restore-home <archive-directory> --approve`). Existing files with differing contents are preserved and listed as conflicts rather than overwritten.
4. Import exported Chromium HTML bookmarks (or HTML bookmarks exported from Firefox’s Library window prior to migration) through your Linux browser’s bookmark manager.

## Optional encrypted transport

The default directory archive is unencrypted so files can be inspected and verified directly on external storage. Keep the backup drive physically private, or seal a verified directory archive into an `age` passphrase-encrypted transport bundle using `sapphire-cli`:

```sh
cargo build --release --locked --no-default-features --features encrypted-transport --bin sapphire-cli
sapphire-cli seal <verified-archive-directory> <new-transport.age>
sapphire-cli unseal <transport.age> <new-archive-directory>
```

Both commands prompt interactively for the passphrase without echoing it. `seal` retains the original archive, and `unseal` authenticates and verifies the unpacked archive before publishing it for normal restoration. Store your passphrase independently.

## Known limitations

- **Alpha validation status:** Core scanning, classification, backup, SHA-256 verification, cross-platform Windows-to-Linux archive interchange, conflict-preserving restoration, and disposable-image media worker checks are automated and verified, while full Windows 10/11 → Ubuntu 26.04 / Linux Mint 22.3 disposable-VM OS installs remain pending (see [STATUS.md](STATUS.md) and [HANDOFF.md](HANDOFF.md)).
- **Reparse points and cloud files:** The Windows scanner skips symbolic links, directory junctions, and reparse points (which can include OneDrive-managed folders) as well as offline cloud placeholders, and reports skipped counts before backup so you can ensure local copies exist.
- **Plaintext GUI archive:** Encrypted `age` transport (`seal` / `unseal`) is currently provided through `sapphire-cli` rather than the graphical wizard.

## Licensing

Sapphire Migration Tool is free software licensed under the [GNU Affero General Public License v3.0 or later](LICENSE) (`AGPL-3.0-or-later`). Third-party icon license notices are located in [licenses/](licenses/).
