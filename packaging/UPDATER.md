# Release and updater workflows

The `release` workflow builds installers via `cargo-packager` across Windows, macOS, and Linux, publishes the GitHub Release in `moiCR/rDM` with release notes extracted from `CHANGELOG.md`, attaches `SHA256SUMS.txt` and `latest.json`, and then invokes the `extensions` workflow to attach `rdm-chrome.zip` and `rdm-firefox.zip`.

## Key generation & GitHub configuration

Public key `371A49087FDA6373` is embedded in `crates/core/src/updater.rs`, so both local builds and CI builds verify signed releases out of the box.

Configure these values in `moiCR/rDM` (**Settings -> Secrets and variables -> Actions**):

- **Secret `CARGO_PACKAGER_SIGN_PRIVATE_KEY`** *(or fallback `RDM_SIGNING_PRIVATE_KEY`, required for signed updates)*: contents of the private Minisign key paired with public key `371A49087FDA6373`. Used automatically by `cargo packager`.
- **Secret `CARGO_PACKAGER_SIGN_PRIVATE_KEY_PASSWORD`** *(or fallback `RDM_SIGNING_PRIVATE_KEY_PASSWORD`, optional)*: password protecting the private signing key.
- **Variable or Secret `RDM_UPDATER_PUBKEY`** *(or fallback `RDM_UPDATER_PUBLIC_KEY`, optional)*: overrides the embedded public key at compile time if rotating keys without editing source first.

GitHub's `GITHUB_TOKEN` publishes releases and assets automatically.

## Verification & installation

- Each release publishes a static `cargo-packager-updater` manifest (`latest.json`) containing `version`, `pub_date` (RFC 3339), `notes`, and `platforms` (`windows-x86_64`, `macos-aarch64`, `macos-x86_64`, `linux-x86_64`), each with `url`, `format` (`nsis`, `app`, or `appimage`), and Minisign `signature`.
- Downloads and Minisign signature verification are handled by `cargo-packager-updater` (`download_extended(...)`) before anything is written or launched:
  - **Windows x64**: verified NSIS installer bytes are written atomically to `%LOCALAPPDATA%\rDM\updates\rDM-<version>-setup.exe` and launched directly with `/S /R` for a silent background update and automatic relaunch (no installer wizard and no hidden PowerShell wrapper). Stale files in the updates directory are cleaned up on startup.
  - **macOS (Apple Silicon & Intel)**: installs the verified `.app.tar.gz` bundle in place and restarts rDM.
  - **Linux AppImage x64**: replaces the verified AppImage in place and restarts rDM.

Release tags must match `version` in `Cargo.toml` (for example `1.4.0` and `v1.4.0`).
