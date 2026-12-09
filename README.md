# <img src="assets/sapphire.svg" width="32" height="32" alt=""> Sapphire Migration Tool

Sapphire is a local Windows-to-Linux migration assistant. It scans and categorizes files, estimates backup storage, creates a verified archive, and restores selected files without overwriting conflicts.

**Experimental alpha. Use disposable data for testing.** The full Windows-to-Ubuntu and Windows-to-Linux Mint installation and restoration workflows are pending validation in disposable VMs.

## What works today

- A desktop wizard for scan consent, application and file review, backup storage, and verified restoration.
- Selective backups with SHA-256 verification, resumable copy receipts, and an optional authenticated transport via the CLI.
- Chromium bookmark export, app compatibility guidance, and opt-in Steam library discovery.
- ISO verification and read-only Windows drive inventory. Prepare the installation USB using the distribution's official tools.

See [implementation status](STATUS.md), [security and limitations](SECURITY.md), and the [changelog](CHANGELOG.md).

![Sapphire's purple welcome screen on Windows](docs/screenshots/welcome.jpg)

See [Linux selection](docs/screenshots/choose-linux.jpg) and [a verified synthetic archive](docs/screenshots/archive-verified.jpg).

## Scan sources and backup destination

Use **Add a drive or folder** on the scan consent screen to include files outside your standard personal folders. Selecting a drive under **Choose backup storage** only sets the archive destination. Whole-drive scans also skip protected system folders, other Windows profiles, hidden top-level entries, and unavailable or linked files.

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

The project source has no general-purpose license grant. Third-party icon notices are in [licenses](licenses/).
