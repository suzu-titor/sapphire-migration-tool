# Contributing to Sapphire

Sapphire preserves personal files during a Windows-to-Linux migration. Treat data integrity, privacy, and accessibility as release requirements.

## Development setup

Install stable Rust and the platform prerequisites in [README.md](README.md). Use synthetic sample data and disposable destination folders for development. Run the following checks before proposing a change.

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --all-targets --all-features
```

Use `cargo test --locked --no-default-features` to check the CLI without the desktop stack. When changing the wizard, inspect the running application at laptop and desktop sizes. Check keyboard focus, text wrapping, scaling, consent, cancellation, and failure messages.

## Data and safety

- Exercise archive creation, verification and restore using synthetic files. Check interrupted operations, invalid inputs and conflicts against existing files.
- Use disposable images or virtual machines for destructive storage tests. Check that system and backup disks are refused before testing writes.
- Exclude host paths, user names, credentials, scan reports, archives and real-device identifiers from issues, commits and screenshots. Use synthetic data and application-only captures for public documentation.
- Report security defects through the process in [SECURITY.md](SECURITY.md). Public reports should contain only sanitized reproduction steps.

Describe the user-facing change and validation results in your pull request. Record platform limitations and the next testable step in [HANDOFF.md](HANDOFF.md). See [SAPPHIRE_SPEC.md](SAPPHIRE_SPEC.md) for product requirements.
