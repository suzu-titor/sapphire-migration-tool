<p align="center"><img src="assets/logo-128.png" width="72" height="72" alt=""></p>
<h1 align="center">Sapphire Migration Tool</h1>
<p align="center">Plan a Windows-to-Linux move, verify your backup, and restore your files locally.</p>

<p align="center">
  <a href="STATUS.md"><img alt="Status: Experimental alpha" src="https://img.shields.io/badge/status-experimental_alpha-7C8EFF?style=flat-square"></a>
  <a href="Cargo.toml"><img alt="Built with Rust" src="https://img.shields.io/badge/built_with-Rust-171922?style=flat-square&amp;logo=rust"></a>
  <a href="LICENSE"><img alt="License: AGPL-3.0-or-later" src="https://img.shields.io/badge/license-AGPL--3.0--or--later-242733?style=flat-square"></a>
  <a href="#build-and-launch"><img alt="Build from source" src="https://img.shields.io/badge/build-from_source-171922?style=flat-square"></a>
  <a href="https://github.com/suzu-titor/sapphire-migration-tool/issues"><img alt="Report an issue on GitHub" src="https://img.shields.io/badge/GitHub-report_an_issue-171922?style=flat-square&amp;logo=github"></a>
</p>

**Experimental alpha. Use disposable data for testing.** The full Windows-to-Ubuntu and Windows-to-Linux Mint workflows still need end-to-end testing in disposable VMs.

![Sapphire desktop wizard on Windows](docs/screenshots/welcome.jpg)

[Migration workflow](#migration-workflow) · [Build and launch](#build-and-launch) · [Restore on Linux](#restore-after-the-linux-installation) · [Security](SECURITY.md) · [Changelog](CHANGELOG.md)

## Migration workflow

1. **Scan on Windows.** Sapphire checks standard personal folders. Use **Add a drive or folder** on the scan consent screen to include files stored elsewhere. Whole-drive scans skip protected system folders, other Windows profiles, hidden top-level entries, and unavailable or linked files.
2. **Review your data.** Choose what to bring and check the minimum and recommended backup capacity. Review application compatibility, export Chromium bookmarks, and opt in to Steam library discovery if needed.
3. **Back up to a separate drive.** **Choose backup storage** sets where Sapphire writes the archive. Sapphire can resume interrupted copies, deduplicates identical files, and verifies the archive with SHA-256. The directory archive uses no compression.
4. **Prepare a Linux installer USB.** Sapphire can verify an ISO checksum and list Windows drives. Write the installer to a separate USB using the distribution’s official instructions.
5. **Restore on Linux.** Open the verified archive, pick a destination, and review any conflicts. Sapphire preserves existing files when names collide.

See [Linux selection](docs/screenshots/choose-linux.jpg), [backup verification](docs/screenshots/archive-verified.jpg), and [restore completion](docs/screenshots/restore-complete.jpg) with synthetic data.

## Build and launch

Use a current stable Rust toolchain, the MSVC C++ build tools on Windows and a graphical desktop with OpenGL on Linux. Run `cargo run --locked --bin sapphire` for the wizard. Run `cargo test --locked` to test. The CLI can build without desktop dependencies.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
cargo build --release --locked --all-features
```

The Windows desktop executable includes the Sapphire icon. See [contributing](CONTRIBUTING.md) for test fixture guidelines.

```text
cargo run --locked --no-default-features --bin sapphire-cli -- --help
sapphire-cli scan <source-directory>
sapphire-cli backup <source-directory> <archive-directory>
sapphire-cli verify <archive-directory>
sapphire-cli restore <archive-directory> <existing-restore-directory> --approve
sapphire-cli check-iso <image.iso> <sha256>
```

Use separate backup and installer drives. The archive directory is the portable backup. Keep it intact and store it privately because the current format is unencrypted. Point the desktop restore workflow at that directory. Choose a dedicated folder for a first restore and review any conflicts before merging files into your home directory.

Authenticate the publisher checksum list before using the ISO checksum check. Follow the official instructions for [Ubuntu](https://documentation.ubuntu.com/security/software-integrity/image-verification/) or [Linux Mint](https://linuxmint-installation-guide.readthedocs.io/en/latest/verify.html).

Additional CLI commands import data through the destination browser and Linux desktop.

```text
sapphire-cli export-bookmarks <restored-Bookmarks-file> <output.html>
sapphire-cli check-signed-iso <image.iso> <checksums> <signature> <trusted-publisher-keyring>
sapphire-cli install-apps vlc
sapphire-cli install-apps vlc --approve
sapphire-cli set-wallpaper <restored-png-or-jpeg> --approve
```

Import the exported HTML from the bookmark manager. The converter includes web bookmarks and their folders. On Linux, the signed ISO command requires `gpgv` and a publisher keyring independently obtained and authenticated using the distribution guide. Package installation uses the configured APT repositories. The command without `--approve` simulates the operation.

## Restore after the Linux installation

Build the Linux binaries on a compatible Linux system with `cargo build --release --locked` and keep a copy of `sapphire` and `sapphire-cli` on the separate migration drive. After installation, copy the binaries to your home folder and grant execute permission with `chmod u+x sapphire sapphire-cli`. Launch `./sapphire` and choose **Restore from backup**. The Linux file chooser requires a desktop portal and its configured backend.

The default graphical restore destination is a dedicated **Sapphire Restored Files** folder. After verification you can explicitly select your current Linux personal folders instead. The equivalent CLI command is `sapphire-cli restore-home <archive-directory> --approve`. Files without a supported personal folder remain in the recovery folder. The archive is retained.

Firefox can export bookmarks to HTML from its library window on Windows. Save that HTML to an included folder and import it through the new browser after restoration.

## Optional encrypted transport

Build the recovery CLI with `cargo build --release --locked --no-default-features --features encrypted-transport --bin sapphire-cli`. After creating and verifying a directory archive, run `sapphire-cli seal <archive-directory> <new-transport.age>`. Open it on the destination with `sapphire-cli unseal <transport.age> <new-archive-directory>`, then restore the verified archive normally. Both operations prompt for the passphrase without echoing it.

The transport uses standard age passphrase encryption. It keeps the original plaintext archive and requires enough private staging space to verify the plaintext during import. Keep track of the passphrase independently. The graphical wizard currently creates a plaintext directory archive.

## Licensing

Sapphire Migration Tool is licensed under the [GNU Affero General Public License v3.0 or later](LICENSE) (`AGPL-3.0-or-later`). Third-party icon notices are in [licenses](licenses/).
