# Security

Migration data stays on local storage. Only scan locations the user has authorized and exclude browser credentials and cloud-only placeholders. The archive contains private paths, data and application inventory. Treat storage and file ownership as sensitive.

The archive is unencrypted. Its checksums detect accidental corruption and do not authenticate the archive's author. Use a destination tree under the current user's control. Portable restore must reject untrusted paths, links and reparse points and preserve existing conflicting data. Test hostile manifests through defensive validation tests. Concurrent hostile filesystem manipulation requires additional security validation before beta.

Report suspected security and data-loss defects privately to the repository owner with synthetic reproduction details and no personal files.

The current build acquires no automatic updates. Signed installers and signed update metadata are release work. The first signed release must document trust roots and key rotation before enabling an updater.

Release builds strip symbols via `[profile.release] strip = "symbols"`. To ensure zero local host or Cargo registry paths appear in release executables (including workspaces whose path contains spaces), build with `CARGO_ENCODED_RUSTFLAGS` remapping Cargo registry, repository, and user-profile prefixes (`--remap-path-prefix=...`) separated by ASCII `0x1F`.

## Dependency audit

The lockfile audit on 2026-12-08 (re-checked against crates.io on 2026-12-09 with no newer semver-compatible patches available) reported three vulnerability advisories and ten maintenance warnings. Beta publication remains gated on dependency remediation and a repeated audit.

- The optional age dependency resolves curve25519-dalek 4.1.3. The advisory identifies stable Rust builds as unaffected for this version. Use stable Rust for the feature. Track an upstream upgrade to the patched dependency. [RustSec advisory](https://rustsec.org/advisories/RUSTSEC-2026-0620.html)
- The Linux accessibility dependency resolves quick-xml 0.30.0 through zbus-lockstep. The inspected integration uses the older parser for crate-bundled AT-SPI XML signature validation. Sapphire accepts no runtime XML input on that path. Keep the dependency upgrade on the beta checklist. [Duplicate-attribute advisory](https://rustsec.org/advisories/RUSTSEC-2026-0194.html) · [Namespace advisory](https://rustsec.org/advisories/RUSTSEC-2026-0195.html)
