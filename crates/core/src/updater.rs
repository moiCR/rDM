use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicU8, AtomicU64, Ordering},
    },
    time::Duration,
};

use cargo_packager_updater::{
    Config, Update, UpdaterBuilder, WindowsConfig, WindowsUpdateInstallMode, semver::Version,
    url::Url,
};
use serde::{Deserialize, Serialize};

use crate::error::EngineError;

const RELEASE_MANIFEST_URL: &str =
    "https://github.com/moiCR/rDM/releases/latest/download/latest.json";
const RELEASE_PAGE_PREFIX: &str = "https://github.com/moiCR/rDM/releases/tag/v";
const DEFAULT_PUBLIC_KEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDM3MUE0OTA4N0ZEQTYzNzMKUldSelk5cC9DRWthTjY4Q09JSEhXa2pOYU1CUDAxVVhiYjRqYW4wTGlkL2Z1ck00Y25GWEJHR2UK";
const PUBKEY_OVERRIDE: Option<&str> = option_env!("RDM_UPDATER_PUBKEY");
const LEGACY_PUBKEY_OVERRIDE: Option<&str> = option_env!("RDM_UPDATER_PUBLIC_KEY");

#[derive(Debug, Default, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum PackageKind {
    Windows,
    AppImage,
    MacApp,
    #[default]
    Manual,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdatePhase {
    #[default]
    Downloading = 0,
    Verifying = 1,
    Installing = 2,
}

#[derive(Default)]
pub struct UpdateProgress {
    pub downloaded_bytes: AtomicU64,
    pub total_bytes: AtomicU64,
    phase: AtomicU8,
}

impl UpdateProgress {
    pub fn downloaded(&self) -> u64 {
        self.downloaded_bytes.load(Ordering::Relaxed)
    }

    pub fn total(&self) -> u64 {
        self.total_bytes.load(Ordering::Relaxed)
    }

    pub fn phase(&self) -> UpdatePhase {
        match self.phase.load(Ordering::Relaxed) {
            1 => UpdatePhase::Verifying,
            2 => UpdatePhase::Installing,
            _ => UpdatePhase::Downloading,
        }
    }

    pub fn set_phase(&self, phase: UpdatePhase) {
        self.phase.store(phase as u8, Ordering::Relaxed);
    }

    pub fn reset(&self, total: u64) {
        self.downloaded_bytes.store(0, Ordering::Relaxed);
        self.total_bytes.store(total, Ordering::Relaxed);
        self.set_phase(UpdatePhase::Downloading);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag_name: String,
    #[serde(default)]
    pub release_notes: String,
    pub html_url: String,
    #[serde(default)]
    pub package: PackageKind,
    #[serde(default)]
    pub auto_install: bool,
}

impl ReleaseInfo {
    pub fn can_auto_install(&self) -> bool {
        self.auto_install && self.package != PackageKind::Manual
    }
}

#[derive(Debug, Clone)]
pub struct PendingUpdate {
    pub info: ReleaseInfo,
    pub update: Update,
}

impl PartialEq for PendingUpdate {
    fn eq(&self, other: &Self) -> bool {
        self.info == other.info
    }
}

impl Eq for PendingUpdate {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateInstallOutcome {
    LaunchingInstaller,
    ReadyToRestart,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn is_newer_version(current: &str, remote: &str) -> bool {
    let parse = |value: &str| {
        let clean = value.trim().trim_start_matches(['v', 'V']);
        Version::parse(clean).ok()
    };

    match (parse(current), parse(remote)) {
        (Some(c), Some(r)) => r > c,
        _ => false,
    }
}

fn select_public_key(raw: Option<&str>) -> Result<String, EngineError> {
    raw.map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| EngineError::UpdateError("updater.missing_public_key".into()))
}

pub fn configured_public_key() -> Result<String, EngineError> {
    #[cfg(any(debug_assertions, test))]
    let runtime_key = std::env::var("RDM_UPDATER_PUBKEY")
        .ok()
        .or_else(|| std::env::var("RDM_UPDATER_PUBLIC_KEY").ok());
    #[cfg(not(any(debug_assertions, test)))]
    let runtime_key: Option<String> = None;

    let candidate = runtime_key
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .or_else(|| PUBKEY_OVERRIDE.map(str::trim).filter(|key| !key.is_empty()))
        .or_else(|| {
            LEGACY_PUBKEY_OVERRIDE
                .map(str::trim)
                .filter(|key| !key.is_empty())
        })
        .unwrap_or(DEFAULT_PUBLIC_KEY);
    select_public_key(Some(candidate))
}

fn detect_package_kind() -> PackageKind {
    if cfg!(target_os = "windows") {
        PackageKind::Windows
    } else if cfg!(target_os = "macos") {
        PackageKind::MacApp
    } else if cfg!(target_os = "linux")
        && std::env::var_os("APPIMAGE").is_some_and(|path| !path.is_empty())
    {
        PackageKind::AppImage
    } else {
        PackageKind::Manual
    }
}

fn manifest_endpoint() -> Result<Url, EngineError> {
    Url::parse(RELEASE_MANIFEST_URL)
        .map_err(|error| EngineError::UpdateError(format!("Invalid updater endpoint: {error}")))
}

fn updates_directory() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("rDM")
        .join("updates")
}

pub fn cleanup_stale_installers() {
    let directory = updates_directory();
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(meta) = std::fs::symlink_metadata(&path)
            && !meta.file_type().is_symlink()
            && meta.is_file()
        {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub async fn check_for_update() -> Result<Option<PendingUpdate>, EngineError> {
    let pubkey = configured_public_key()?;
    let endpoint = manifest_endpoint()?;
    let current = Version::parse(current_version())
        .map_err(|error| EngineError::UpdateError(format!("Invalid app version: {error}")))?;

    tokio::task::spawn_blocking(move || {
        let config = Config {
            endpoints: vec![endpoint],
            pubkey,
            windows: Some(WindowsConfig {
                installer_args: None,
                install_mode: Some(WindowsUpdateInstallMode::Quiet),
            }),
        };

        let updater = UpdaterBuilder::new(current, config)
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|error| EngineError::UpdateError(error.to_string()))?;

        match updater.check() {
            Ok(Some(update)) => {
                let version = update
                    .version
                    .trim()
                    .trim_start_matches(['v', 'V'])
                    .to_owned();
                let package = detect_package_kind();
                let info = ReleaseInfo {
                    tag_name: format!("v{version}"),
                    html_url: format!("{RELEASE_PAGE_PREFIX}{version}"),
                    release_notes: update.body.clone().unwrap_or_default(),
                    auto_install: package != PackageKind::Manual,
                    package,
                    version,
                };
                Ok(Some(PendingUpdate { info, update }))
            }
            Ok(None) => Ok(None),
            Err(error) => {
                let message = error.to_string();
                if message.contains("404") || message.contains("release not found") {
                    Ok(None)
                } else {
                    Err(EngineError::UpdateError(message))
                }
            }
        }
    })
    .await?
}

#[cfg(windows)]
fn stage_and_launch_windows_installer(version: &str, bytes: &[u8]) -> Result<(), EngineError> {
    use std::io::Write;

    let directory = updates_directory();
    std::fs::create_dir_all(&directory)?;
    let safe_version: String = version
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_'))
        .collect();
    if safe_version.is_empty() {
        return Err(EngineError::UpdateError("updater.invalid_package".into()));
    }

    let installer_path = directory.join(format!("rDM-{safe_version}-{}.exe", uuid::Uuid::new_v4()));

    let write_result = (|| -> Result<(), EngineError> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&installer_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        Ok(())
    })();

    if let Err(error) = write_result {
        let _ = std::fs::remove_file(&installer_path);
        return Err(error);
    }

    if let Err(error) = std::process::Command::new(&installer_path)
        .args(["/S", "/R"])
        .spawn()
    {
        let _ = std::fs::remove_file(&installer_path);
        return Err(EngineError::UpdateError(error.to_string()));
    }

    Ok(())
}

pub async fn download_and_install(
    pending: PendingUpdate,
    progress: Arc<UpdateProgress>,
) -> Result<UpdateInstallOutcome, EngineError> {
    if !pending.info.can_auto_install() {
        return Err(EngineError::UpdateError(
            "Automatic updates are unavailable for this installation".into(),
        ));
    }

    let version = pending.info.version.clone();
    let update = pending.update;
    progress.reset(0);

    tokio::task::spawn_blocking(move || {
        let dl_progress = Arc::clone(&progress);
        let finish_progress = Arc::clone(&progress);

        let bytes = update
            .download_extended(
                move |chunk_len, content_length| {
                    if let Some(total) = content_length {
                        dl_progress.total_bytes.store(total, Ordering::Relaxed);
                    }
                    dl_progress
                        .downloaded_bytes
                        .fetch_add(chunk_len as u64, Ordering::Relaxed);
                },
                move || {
                    finish_progress.set_phase(UpdatePhase::Verifying);
                },
            )
            .map_err(|error| EngineError::UpdateError(error.to_string()))?;

        progress.set_phase(UpdatePhase::Installing);

        #[cfg(windows)]
        {
            stage_and_launch_windows_installer(&version, &bytes)?;
            Ok(UpdateInstallOutcome::LaunchingInstaller)
        }

        #[cfg(not(windows))]
        {
            let _ = version;
            update
                .install(bytes)
                .map_err(|error| EngineError::UpdateError(error.to_string()))?;
            Ok(UpdateInstallOutcome::ReadyToRestart)
        }
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{Engine, engine::general_purpose::STANDARD};
    use minisign_verify::PublicKey;

    #[test]
    fn current_version_parses_as_semver() {
        assert!(Version::parse(current_version()).is_ok());
    }

    #[test]
    fn embedded_public_key_is_valid_minisign_key() -> Result<(), Box<dyn std::error::Error>> {
        let key_b64 = configured_public_key()?;
        let decoded = STANDARD.decode(key_b64)?;
        let text = String::from_utf8(decoded)?;
        PublicKey::decode(text.trim())?;
        Ok(())
    }

    #[test]
    fn endpoint_url_is_valid_https() -> Result<(), EngineError> {
        let url = manifest_endpoint()?;
        assert_eq!(url.scheme(), "https");
        assert!(url.as_str().ends_with("/latest.json"));
        Ok(())
    }

    #[test]
    fn test_is_newer_version() {
        assert!(is_newer_version("1.3.2", "1.4.0"));
        assert!(is_newer_version("1.3.2", "v2.0.0"));
        assert!(!is_newer_version("1.4.0", "1.4.0"));
        assert!(!is_newer_version("1.4.0", "1.3.9"));
        assert!(!is_newer_version("1.4.0", "not-a-version"));
    }

    #[test]
    fn select_public_key_rejects_empty() {
        assert!(select_public_key(None).is_err());
        assert!(select_public_key(Some("   ")).is_err());
        assert!(select_public_key(Some("abc")).is_ok());
    }
}
