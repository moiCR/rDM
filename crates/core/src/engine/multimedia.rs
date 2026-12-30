use std::{
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering},
};

use rdm_config::ConfigManager;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

use crate::{
    disk::DiskManager,
    error::EngineError,
    task::{DownloadSegment, PersistedTask, PostProcessAction, Task, TaskStatus},
};

use super::{
    EngineModule, ResourceProbe,
    transfer::{
        decode_and_sanitize_filename, download_to_path, extract_file_name_from_url, stream_request,
    },
};

const YOUTUBE_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct YouTubeFormat {
    pub category: String,
    pub url: String,
    pub filename: String,
    pub quality: String,
    pub ext: String,
    pub size_bytes: u64,
    pub video_size: u64,
    pub audio_url: Option<String>,
    pub audio_size: u64,
    pub mp3_bitrate: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FfmpegStatus {
    #[default]
    Idle,
    Checking,
    Downloading {
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    Ready,
    Error(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum YtDlpStatus {
    #[default]
    Idle,
    Checking,
    Downloading {
        downloaded_bytes: u64,
        total_bytes: u64,
    },
    Ready,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaFormat {
    pub label: String,
    pub ext: String,
    pub url: String,
    pub filename: String,
    pub size_bytes: u64,
    pub video_size: u64,
    pub audio_url: Option<String>,
    pub audio_size: u64,
    pub mp3_bitrate: Option<u32>,
    pub headers: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaProbe {
    pub title: String,
    pub uploader: Option<String>,
    pub duration_secs: Option<u64>,
    pub formats: Vec<MediaFormat>,
}

pub(super) struct MultimediaModule {
    ffmpeg_install: tokio::sync::Mutex<()>,
    ffmpeg_status: tokio::sync::watch::Sender<FfmpegStatus>,
    ytdlp_install: tokio::sync::Mutex<()>,
    ytdlp_status: tokio::sync::watch::Sender<YtDlpStatus>,
    client: reqwest::Client,
    config: Arc<ConfigManager>,
    disk_manager: Arc<DiskManager>,
}

impl EngineModule for MultimediaModule {
    async fn probe(
        &self,
        url: &str,
        _referer: Option<&str>,
    ) -> Result<Option<ResourceProbe>, EngineError> {
        if let Some(video_id) = extract_youtube_video_id(url) {
            let formats = self.resolve_youtube_formats(&video_id).await?;
            if let Some(first) = formats.into_iter().next() {
                let post_process = match (first.audio_url, first.mp3_bitrate) {
                    (Some(audio_url), _) if first.audio_size > 0 => {
                        Some(PostProcessAction::MuxVideoAudio {
                            video_size: first.video_size,
                            audio_url,
                            audio_size: first.audio_size,
                        })
                    }
                    (_, Some(bitrate_kbps)) => Some(PostProcessAction::ConvertMp3 { bitrate_kbps }),
                    _ => None,
                };
                return Ok(Some(ResourceProbe {
                    url: first.url,
                    file_name: first.filename,
                    total_size: first.size_bytes,
                    supports_ranges: true,
                    content_type: Some("video/mp4".to_string()),
                    post_process,
                }));
            }
            return Err(EngineError::HttpStatus(reqwest::StatusCode::NOT_FOUND));
        }

        if url.contains("googlevideo.com/videoplayback")
            && let Some(clen) = extract_query_u64(url, "clen")
            && clen > 0
        {
            return Ok(Some(ResourceProbe {
                url: url.to_string(),
                file_name: extract_file_name_from_url(url),
                total_size: clen,
                supports_ranges: true,
                content_type: Some("video/mp4".to_string()),
                post_process: None,
            }));
        }

        Ok(None)
    }
}

impl MultimediaModule {
    pub(super) fn new(
        client: reqwest::Client,
        config: Arc<ConfigManager>,
        disk_manager: Arc<DiskManager>,
    ) -> Self {
        Self {
            ffmpeg_install: tokio::sync::Mutex::new(()),
            ffmpeg_status: tokio::sync::watch::channel(FfmpegStatus::Idle).0,
            ytdlp_install: tokio::sync::Mutex::new(()),
            ytdlp_status: tokio::sync::watch::channel(YtDlpStatus::Idle).0,
            client,
            config,
            disk_manager,
        }
    }

    pub(super) fn subscribe_ffmpeg_status(&self) -> tokio::sync::watch::Receiver<FfmpegStatus> {
        self.ffmpeg_status.subscribe()
    }

    pub(super) fn subscribe_ytdlp_status(&self) -> tokio::sync::watch::Receiver<YtDlpStatus> {
        self.ytdlp_status.subscribe()
    }

    pub(super) async fn ensure_ytdlp(self: &Arc<Self>) -> Result<PathBuf, String> {
        let module = Arc::clone(self);
        tokio::spawn(async move {
            let _guard = module.ytdlp_install.lock().await;
            module.ytdlp_status.send_replace(YtDlpStatus::Checking);
            let result = module.find_or_install_ytdlp().await;
            module.ytdlp_status.send_replace(match &result {
                Ok(_) => YtDlpStatus::Ready,
                Err(error) => YtDlpStatus::Error(error.clone()),
            });
            result
        })
        .await
        .map_err(|error| error.to_string())?
    }

    pub(super) async fn probe_media(self: &Arc<Self>, url: &str) -> Result<MediaProbe, String> {
        let parsed = reqwest::Url::parse(url.trim())
            .map_err(|_| "Only http and https URLs are supported.".to_string())?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err("Only http and https URLs are supported.".to_string());
        }
        let binary = self.ensure_ytdlp().await?;
        let mut command = tokio::process::Command::new(&binary);
        command
            .arg("--dump-single-json")
            .arg("--no-playlist")
            .arg("--no-warnings")
            .arg("--skip-download")
            .arg("--")
            .arg(parsed.as_str())
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        #[cfg(windows)]
        command.creation_flags(0x0800_0000);
        let output = tokio::time::timeout(std::time::Duration::from_secs(45), command.output())
            .await
            .map_err(|_| "yt-dlp timed out while probing media.".to_string())?
            .map_err(|error| error.to_string())?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if stderr.is_empty() {
                "yt-dlp failed to probe media.".to_string()
            } else {
                stderr
            });
        }
        let stdout = String::from_utf8(output.stdout).map_err(|error| error.to_string())?;
        parse_ytdlp_json(&stdout)
    }

    async fn find_or_install_ytdlp(&self) -> Result<PathBuf, String> {
        let state_dir = self.config.config().state_dir;
        let binary_name = if cfg!(windows) {
            "yt-dlp.exe"
        } else {
            "yt-dlp"
        };
        let local_binary = state_dir.join("bin").join(binary_name);
        if tokio::fs::try_exists(&local_binary)
            .await
            .map_err(|error| error.to_string())?
        {
            check_ytdlp_binary(&local_binary).await?;
            return Ok(local_binary);
        }
        if check_ytdlp_binary(Path::new(binary_name)).await.is_ok() {
            return Ok(PathBuf::from(binary_name));
        }
        let asset = ytdlp_asset(std::env::consts::OS, std::env::consts::ARCH).ok_or_else(|| {
            "Automatic yt-dlp installation is unavailable for this platform. Install yt-dlp on PATH."
                .to_string()
        })?;
        tokio::fs::create_dir_all(state_dir.join("bin"))
            .await
            .map_err(|error| error.to_string())?;
        let base = "https://github.com/yt-dlp/yt-dlp/releases/latest/download";
        let sums = self
            .client
            .get(format!("{base}/SHA2-256SUMS"))
            .timeout(std::time::Duration::from_secs(60))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| error.to_string())?
            .text()
            .await
            .map_err(|error| error.to_string())?;
        let checksum = parse_sha256sums(&sums, asset)
            .ok_or_else(|| format!("SHA-256 checksum for {asset} not found."))?;
        let temporary = state_dir
            .join("bin")
            .join(format!("yt-dlp-{}.part", Uuid::new_v4()));
        let result = self
            .install_ytdlp_binary(base, asset, &checksum, &temporary, &local_binary)
            .await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&temporary).await;
        }
        result?;
        Ok(local_binary)
    }

    async fn install_ytdlp_binary(
        &self,
        base: &str,
        asset: &str,
        checksum: &str,
        temporary: &Path,
        destination: &Path,
    ) -> Result<(), String> {
        use futures_util::StreamExt;
        use sha2::{Digest, Sha256};
        use tokio::io::AsyncWriteExt;

        let response = self
            .client
            .get(format!("{base}/{asset}"))
            .timeout(std::time::Duration::from_secs(300))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| error.to_string())?;
        let total_bytes = response.content_length().unwrap_or(0);
        let mut downloaded_bytes = 0_u64;
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(temporary)
            .await
            .map_err(|error| error.to_string())?;
        let mut hasher = Sha256::new();
        let mut stream = response.bytes_stream();
        self.ytdlp_status.send_replace(YtDlpStatus::Downloading {
            downloaded_bytes,
            total_bytes,
        });
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|error| error.to_string())?;
            downloaded_bytes = downloaded_bytes.saturating_add(chunk.len() as u64);
            if downloaded_bytes > 100 * 1024 * 1024 {
                return Err("yt-dlp download exceeds the size limit.".into());
            }
            file.write_all(&chunk)
                .await
                .map_err(|error| error.to_string())?;
            hasher.update(&chunk);
            self.ytdlp_status.send_replace(YtDlpStatus::Downloading {
                downloaded_bytes,
                total_bytes,
            });
        }
        file.sync_all().await.map_err(|error| error.to_string())?;
        drop(file);
        if hex::encode(hasher.finalize()) != checksum {
            return Err("yt-dlp SHA-256 verification failed.".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = tokio::fs::metadata(temporary)
                .await
                .map_err(|error| error.to_string())?
                .permissions();
            perms.set_mode(0o755);
            tokio::fs::set_permissions(temporary, perms)
                .await
                .map_err(|error| error.to_string())?;
        }
        tokio::fs::rename(temporary, destination)
            .await
            .map_err(|error| error.to_string())?;
        check_ytdlp_binary(destination).await
    }

    pub(super) async fn ensure_ffmpeg(self: &Arc<Self>) -> Result<PathBuf, String> {
        let module = Arc::clone(self);
        tokio::spawn(async move {
            let _guard = module.ffmpeg_install.lock().await;
            module.ffmpeg_status.send_replace(FfmpegStatus::Checking);
            let result = module.find_or_install_ffmpeg().await;
            module.ffmpeg_status.send_replace(match &result {
                Ok(_) => FfmpegStatus::Ready,
                Err(error) => FfmpegStatus::Error(error.clone()),
            });
            result
        })
        .await
        .map_err(|error| error.to_string())?
    }

    async fn find_or_install_ffmpeg(&self) -> Result<PathBuf, String> {
        let state_dir = self.config.config().state_dir;
        let binary_name = if cfg!(windows) {
            "ffmpeg.exe"
        } else {
            "ffmpeg"
        };
        let local_binary = state_dir.join("bin").join(binary_name);
        if tokio::fs::try_exists(&local_binary)
            .await
            .map_err(|error| error.to_string())?
        {
            check_ffmpeg_binary(&local_binary).await?;
            return Ok(local_binary);
        }
        if check_ffmpeg_binary(Path::new(binary_name)).await.is_ok() {
            return Ok(PathBuf::from(binary_name));
        }
        let (platform, checksum) = ffmpeg_asset(std::env::consts::OS, std::env::consts::ARCH)
            .ok_or_else(|| "Automatic FFmpeg installation is unavailable for this platform. Install FFmpeg on PATH.".to_string())?;
        tokio::fs::create_dir_all(state_dir.join("bin"))
            .await
            .map_err(|error| error.to_string())?;
        let temporary = state_dir
            .join("bin")
            .join(format!("ffmpeg-{}.part", Uuid::new_v4()));
        let result = self
            .install_ffmpeg_binary(
                "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1",
                platform,
                checksum,
                &temporary,
                &local_binary,
            )
            .await;
        if result.is_err() {
            let _ = tokio::fs::remove_file(&temporary).await;
        }
        result?;
        Ok(local_binary)
    }

    async fn install_ffmpeg_binary(
        &self,
        base: &str,
        platform: &str,
        checksum: &str,
        temporary: &Path,
        destination: &Path,
    ) -> Result<(), String> {
        use futures_util::StreamExt;
        use sha2::{Digest, Sha256};
        use tokio::io::AsyncWriteExt;

        let response = self
            .client
            .get(format!("{base}/ffmpeg-{platform}"))
            .timeout(std::time::Duration::from_secs(600))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| error.to_string())?;
        let total_bytes = response.content_length().unwrap_or(0);
        let mut downloaded_bytes = 0_u64;
        let mut file = tokio::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(temporary)
            .await
            .map_err(|error| error.to_string())?;
        let mut hasher = Sha256::new();
        let mut stream = response.bytes_stream();
        self.ffmpeg_status.send_replace(FfmpegStatus::Downloading {
            downloaded_bytes,
            total_bytes,
        });
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|error| error.to_string())?;
            downloaded_bytes = downloaded_bytes.saturating_add(chunk.len() as u64);
            if downloaded_bytes > 200 * 1024 * 1024 {
                return Err("FFmpeg download exceeds the size limit.".into());
            }
            file.write_all(&chunk)
                .await
                .map_err(|error| error.to_string())?;
            hasher.update(&chunk);
            self.ffmpeg_status.send_replace(FfmpegStatus::Downloading {
                downloaded_bytes,
                total_bytes,
            });
        }
        file.sync_all().await.map_err(|error| error.to_string())?;
        drop(file);
        if hex::encode(hasher.finalize()) != checksum {
            return Err("FFmpeg SHA-256 verification failed.".into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            tokio::fs::set_permissions(temporary, std::fs::Permissions::from_mode(0o755))
                .await
                .map_err(|error| error.to_string())?;
        }
        check_ffmpeg_binary(temporary).await?;
        for suffix in ["LICENSE", "README"] {
            let bytes = self
                .client
                .get(format!("{base}/{platform}.{suffix}"))
                .timeout(std::time::Duration::from_secs(30))
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(|error| error.to_string())?
                .bytes()
                .await
                .map_err(|error| error.to_string())?;
            tokio::fs::write(destination.with_extension(suffix), bytes)
                .await
                .map_err(|error| error.to_string())?;
        }
        tokio::fs::rename(temporary, destination)
            .await
            .map_err(|error| error.to_string())
    }

    pub(super) async fn resolve_youtube_formats(
        &self,
        video_id: &str,
    ) -> Result<Vec<YouTubeFormat>, EngineError> {
        if video_id.len() != 11
            || !video_id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        {
            return Err(EngineError::InvalidUrl(video_id.to_string()));
        }
        let visitor_data = self.fetch_youtube_visitor_data(video_id).await;

        let mut client_obj = serde_json::json!({
            "clientName": "VISIONOS",
            "clientVersion": "1.02",
            "deviceMake": "Apple",
            "deviceModel": "RealityDevice17,1",
            "osName": "visionOS",
            "osVersion": "26.5.23O471",
            "userAgent": YOUTUBE_USER_AGENT
        });
        if let Some(ref vd) = visitor_data
            && let Some(map) = client_obj.as_object_mut()
        {
            map.insert(
                "visitorData".to_string(),
                serde_json::Value::String(vd.clone()),
            );
        }

        let payload = serde_json::json!({
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true,
            "context": {
                "client": client_obj
            }
        });

        let mut req = self
            .client
            .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
            .header(reqwest::header::USER_AGENT, YOUTUBE_USER_AGENT)
            .header(reqwest::header::CONTENT_TYPE, "application/json")
            .header(reqwest::header::ORIGIN, "https://www.youtube.com")
            .header("X-YouTube-Client-Name", "101")
            .header("X-YouTube-Client-Version", "1.02");

        if let Some(ref vd) = visitor_data {
            req = req.header("X-Goog-Visitor-Id", vd.as_str());
        }

        let response = req.body(payload.to_string()).send().await?;

        if !response.status().is_success() {
            return Err(EngineError::HttpStatus(response.status()));
        }

        let body_bytes = response.bytes().await?;
        let json: serde_json::Value = serde_json::from_slice(&body_bytes)?;
        let raw_title = json
            .get("videoDetails")
            .and_then(|v| v.get("title"))
            .and_then(|t| t.as_str())
            .unwrap_or("youtube_video");
        let clean_title = decode_and_sanitize_filename(raw_title);

        let mut results = Vec::new();
        let adaptive = json
            .get("streamingData")
            .and_then(|s| s.get("adaptiveFormats"))
            .and_then(|f| f.as_array());

        let mut best_m4a: Option<(String, u64, bool)> = None;
        let mut best_audio_for_mp3: Option<(String, u64, bool)> = None;

        if let Some(adaptive_list) = adaptive {
            for fmt in adaptive_list {
                let itag = fmt.get("itag").and_then(|i| i.as_u64()).unwrap_or(0);
                let Some(url) = fmt.get("url").and_then(|u| u.as_str()) else {
                    continue;
                };
                let size_bytes = fmt
                    .get("contentLength")
                    .and_then(|c| c.as_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);
                let is_original = !url.contains("dubbed-auto")
                    && fmt
                        .get("audioTrack")
                        .and_then(|a| a.get("audioIsDefault"))
                        .and_then(|d| d.as_bool())
                        .unwrap_or(true);

                if itag == 140
                    && best_m4a
                        .as_ref()
                        .is_none_or(|(_, existing_sz, existing_orig)| {
                            (is_original && !*existing_orig)
                                || (is_original == *existing_orig && size_bytes > *existing_sz)
                        })
                {
                    best_m4a = Some((url.to_string(), size_bytes, is_original));
                }

                if (itag == 140 || itag == 251)
                    && best_audio_for_mp3
                        .as_ref()
                        .is_none_or(|(_, existing_sz, existing_orig)| {
                            (is_original && !*existing_orig)
                                || (is_original == *existing_orig && size_bytes > *existing_sz)
                        })
                {
                    best_audio_for_mp3 = Some((url.to_string(), size_bytes, is_original));
                }
            }

            if best_m4a.is_none() {
                for fmt in adaptive_list {
                    let itag = fmt.get("itag").and_then(|i| i.as_u64()).unwrap_or(0);
                    let Some(url) = fmt.get("url").and_then(|u| u.as_str()) else {
                        continue;
                    };
                    let size_bytes = fmt
                        .get("contentLength")
                        .and_then(|c| c.as_str())
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(0);
                    if itag == 139 {
                        best_m4a = Some((url.to_string(), size_bytes, true));
                        break;
                    }
                }
            }
        }
        let best_m4a = best_m4a.map(|(u, s, _)| (u, s));
        let best_audio_for_mp3 = best_audio_for_mp3.map(|(u, s, _)| (u, s));

        let target_resolutions = [
            ("2160p", "2160p 4K"),
            ("1440p", "1440p 2K"),
            ("1080p", "1080p HD"),
            ("720p", "720p HD"),
            ("480p", "480p"),
            ("360p", "360p"),
            ("240p", "240p"),
            ("144p", "144p"),
        ];

        if let Some(adaptive_list) = adaptive
            && let Some((ref m4a_url, m4a_size)) = best_m4a
        {
            for (res_key, res_label) in target_resolutions {
                let mut selected_fmt: Option<(&str, u64, bool)> = None;

                for fmt in adaptive_list {
                    let mime = fmt.get("mimeType").and_then(|m| m.as_str()).unwrap_or("");
                    if !mime.starts_with("video/mp4") {
                        continue;
                    }
                    let q_label = fmt
                        .get("qualityLabel")
                        .and_then(|q| q.as_str())
                        .unwrap_or("");
                    if !q_label.starts_with(res_key) {
                        continue;
                    }
                    let Some(url) = fmt.get("url").and_then(|u| u.as_str()) else {
                        continue;
                    };
                    let video_size = fmt
                        .get("contentLength")
                        .and_then(|c| c.as_str())
                        .and_then(|s| s.parse::<u64>().ok())
                        .unwrap_or(0);
                    if video_size == 0 {
                        continue;
                    }
                    let is_avc1 = mime.contains("avc1");

                    match selected_fmt {
                        None => selected_fmt = Some((url, video_size, is_avc1)),
                        Some((_, existing_sz, existing_avc1)) => {
                            if (is_avc1 && !existing_avc1)
                                || (is_avc1 == existing_avc1 && video_size > existing_sz)
                            {
                                selected_fmt = Some((url, video_size, is_avc1));
                            }
                        }
                    }
                }

                if let Some((video_url, video_size, _)) = selected_fmt {
                    results.push(YouTubeFormat {
                        category: "video".to_string(),
                        url: video_url.to_string(),
                        filename: format!("{clean_title} ({res_key}).mp4"),
                        quality: res_label.to_string(),
                        ext: "MP4".to_string(),
                        size_bytes: video_size + m4a_size,
                        video_size,
                        audio_url: Some(m4a_url.clone()),
                        audio_size: m4a_size,
                        mp3_bitrate: None,
                    });
                }
            }
        }

        if results.is_empty()
            && let Some(formats) = json
                .get("streamingData")
                .and_then(|s| s.get("formats"))
                .and_then(|f| f.as_array())
        {
            for fmt in formats {
                let Some(url) = fmt.get("url").and_then(|u| u.as_str()) else {
                    continue;
                };
                let quality = fmt
                    .get("qualityLabel")
                    .and_then(|q| q.as_str())
                    .unwrap_or("360p");
                let size_bytes = fmt
                    .get("contentLength")
                    .and_then(|c| c.as_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0);

                results.push(YouTubeFormat {
                    category: "video".to_string(),
                    url: url.to_string(),
                    filename: format!("{clean_title} ({quality}).mp4"),
                    quality: quality.to_string(),
                    ext: "MP4".to_string(),
                    size_bytes,
                    video_size: size_bytes,
                    audio_url: None,
                    audio_size: 0,
                    mp3_bitrate: None,
                });
            }
        }

        let length_secs = json
            .get("videoDetails")
            .and_then(|v| v.get("lengthSeconds"))
            .and_then(|l| l.as_str())
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(0);

        if let Some((audio_url, audio_size)) = best_audio_for_mp3.or(best_m4a) {
            for (bitrate, label) in [
                (320u32, "320 kbps (Alta)"),
                (192u32, "192 kbps (Media)"),
                (128u32, "128 kbps (Estándar)"),
            ] {
                let estimated_mp3_size = if length_secs > 0 {
                    (length_secs * u64::from(bitrate) * 1000) / 8
                } else {
                    audio_size
                };
                results.push(YouTubeFormat {
                    category: "audio".to_string(),
                    url: audio_url.clone(),
                    filename: format!("{clean_title} ({bitrate}kbps).mp3"),
                    quality: label.to_string(),
                    ext: "MP3".to_string(),
                    size_bytes: estimated_mp3_size,
                    video_size: audio_size,
                    audio_url: None,
                    audio_size: 0,
                    mp3_bitrate: Some(bitrate),
                });
            }
        }

        Ok(results)
    }

    async fn fetch_youtube_visitor_data(&self, video_id: &str) -> Option<String> {
        let watch_url = format!("https://www.youtube.com/watch?v={video_id}");
        if let Ok(resp) = self
            .client
            .get(&watch_url)
            .header(
                reqwest::header::USER_AGENT,
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
            )
            .send()
            .await
            && let Ok(text) = resp.text().await
        {
            let marker = "\"VISITOR_DATA\":\"";
            if let Some(start) = text.find(marker) {
                let rest = &text[start + marker.len()..];
                if let Some(end) = rest.find('"') {
                    let vd = rest[..end].trim();
                    if !vd.is_empty() {
                        return Some(vd.to_string());
                    }
                }
            }
        }
        None
    }

    pub(super) async fn infer_post_process(
        &self,
        url: &str,
        filename: Option<&str>,
        referer: Option<&str>,
    ) -> Option<PostProcessAction> {
        if !url.contains("googlevideo.com/videoplayback") {
            return None;
        }
        if filename.is_some_and(|name| name.to_lowercase().ends_with(".mp3")) {
            return Some(PostProcessAction::ConvertMp3 { bitrate_kbps: 192 });
        }
        if !url.contains("mime=video") {
            return None;
        }

        let video_id = extract_youtube_video_id(referer?)?;
        let format = self
            .resolve_youtube_formats(&video_id)
            .await
            .ok()?
            .into_iter()
            .find(|format| format.audio_url.is_some())?;
        Some(PostProcessAction::MuxVideoAudio {
            video_size: 0,
            audio_url: format.audio_url?,
            audio_size: format.audio_size,
        })
    }

    pub(super) fn primary_target(&self, task: &Task) -> (PathBuf, u64) {
        match &task.post_process {
            Some(PostProcessAction::MuxVideoAudio { video_size, .. }) => {
                (temp_part_path(&task.output_path, "video.part"), *video_size)
            }
            Some(PostProcessAction::ConvertMp3 { .. }) => (
                temp_part_path(&task.output_path, "audio.part"),
                task.total_size,
            ),
            None => (task.output_path.clone(), task.total_size),
        }
    }

    pub(super) fn spawn_companion_stream(
        &self,
        task: &Arc<Task>,
        cancellation_token: &CancellationToken,
    ) -> Option<JoinHandle<Result<(), EngineError>>> {
        let Some(PostProcessAction::MuxVideoAudio {
            audio_url,
            audio_size,
            ..
        }) = &task.post_process
        else {
            return None;
        };

        let audio_target_path = temp_part_path(&task.output_path, "audio.part");
        let client = self.client.clone();
        let disk_manager = Arc::clone(&self.disk_manager);
        let config = Arc::clone(&self.config);
        let task = Arc::clone(task);
        let audio_url = audio_url.clone();
        let audio_size = *audio_size;
        let token = cancellation_token.clone();

        Some(tokio::spawn(async move {
            download_companion_stream(
                client,
                disk_manager,
                config,
                task,
                audio_url,
                audio_target_path,
                audio_size,
                token,
            )
            .await
        }))
    }

    pub(super) async fn prepare_conversion(self: &Arc<Self>, task: &Task) -> Result<u64, String> {
        self.discard_staging(task).await;
        let staged_path = staging_path(&task.output_path, task.id);
        for (path, expected_size) in track_paths(
            &task.output_path,
            task.total_size,
            task.post_process.as_ref(),
        ) {
            let metadata = tokio::fs::metadata(&path).await.map_err(|error| {
                format!("No se puede leer la pista {}: {error}", path.display())
            })?;
            if !metadata.is_file()
                || metadata.len() == 0
                || (expected_size > 0 && metadata.len() != expected_size)
            {
                return Err(format!("La pista {} está incompleta.", path.display()));
            }
        }

        let ffmpeg = self.ensure_ffmpeg().await?;
        match &task.post_process {
            Some(PostProcessAction::MuxVideoAudio { .. }) => {
                let video = temp_part_path(&task.output_path, "video.part");
                let audio = temp_part_path(&task.output_path, "audio.part");
                run_ffmpeg_mux(&ffmpeg, &video, &audio, &staged_path).await?;
            }
            Some(PostProcessAction::ConvertMp3 { bitrate_kbps }) => {
                let audio = temp_part_path(&task.output_path, "audio.part");
                run_ffmpeg_mp3(&ffmpeg, &audio, &staged_path, *bitrate_kbps).await?;
            }
            None => return Err("La descarga no tiene una conversión pendiente.".into()),
        }

        validate_staging(&staged_path).await
    }

    pub(super) async fn publish_conversion(&self, task: &Task) -> Result<(), String> {
        match tokio::fs::symlink_metadata(&task.output_path).await {
            Ok(_) => {
                return Err(format!(
                    "El destino {} ya existe.",
                    task.output_path.display()
                ));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("No se puede comprobar el destino: {error}")),
        }
        tokio::fs::rename(staging_path(&task.output_path, task.id), &task.output_path)
            .await
            .map_err(|error| format!("No se puede publicar la conversión: {error}"))
    }

    pub(super) async fn discard_staging(&self, task: &Task) {
        let _ = tokio::fs::remove_file(staging_path(&task.output_path, task.id)).await;
    }

    pub(super) async fn remove_parts(&self, task: &Task) {
        for (path, _) in track_paths(
            &task.output_path,
            task.total_size,
            task.post_process.as_ref(),
        ) {
            let _ = tokio::fs::remove_file(path).await;
        }
    }

    pub(super) fn recover_conversion(persisted: &mut PersistedTask) {
        let TaskStatus::Processing { staged_size } = persisted.status else {
            return;
        };
        let staged_path = staging_path(&persisted.output_path, persisted.id);
        if persisted.post_process.is_some()
            && let Some(size) = staged_size.filter(|&size| size > 0)
            && std::fs::symlink_metadata(&staged_path)
                .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
            && let Ok(metadata) = std::fs::symlink_metadata(&persisted.output_path)
            && metadata.is_file()
            && metadata.len() == size
        {
            for (path, _) in track_paths(
                &persisted.output_path,
                persisted.total_size,
                persisted.post_process.as_ref(),
            ) {
                let _ = std::fs::remove_file(path);
            }
            persisted.status = TaskStatus::Completed;
            persisted.completed_at = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs());
        }
    }
}

async fn validate_staging(path: &Path) -> Result<u64, String> {
    let output = tokio::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .await
        .map_err(|error| format!("No se puede abrir la salida de FFmpeg: {error}"))?;
    let metadata = output.metadata().await.map_err(|error| error.to_string())?;
    if !metadata.is_file() || metadata.len() == 0 {
        return Err("FFmpeg produjo un archivo vacío.".into());
    }
    output.sync_all().await.map_err(|error| error.to_string())?;
    Ok(metadata.len())
}

pub(super) fn track_paths(
    path: &Path,
    total_size: u64,
    action: Option<&PostProcessAction>,
) -> impl Iterator<Item = (PathBuf, u64)> {
    let (video, audio) = match action {
        Some(PostProcessAction::MuxVideoAudio {
            video_size,
            audio_size,
            ..
        }) => (Some(*video_size), Some(*audio_size)),
        Some(PostProcessAction::ConvertMp3 { .. }) => (None, Some(total_size)),
        None => (None, None),
    };
    video
        .map(|size| (temp_part_path(path, "video.part"), size))
        .into_iter()
        .chain(audio.map(|size| (temp_part_path(path, "audio.part"), size)))
}

pub(super) fn staging_path(output_path: &Path, task_id: Uuid) -> PathBuf {
    output_path.with_file_name(format!(".rdm-{task_id}.conversion.part"))
}

pub(super) fn stream_user_agent(url: &str) -> Option<&'static str> {
    url.contains("googlevideo.com")
        .then_some(YOUTUBE_USER_AGENT)
}

pub(crate) fn normalize_post_process(
    probed_size: u64,
    post_process: Option<PostProcessAction>,
) -> (u64, Option<PostProcessAction>) {
    match post_process {
        Some(PostProcessAction::MuxVideoAudio {
            video_size,
            audio_url,
            audio_size,
        }) => {
            let video_size = if video_size > 0 {
                video_size
            } else {
                probed_size
            };
            (
                video_size + audio_size,
                Some(PostProcessAction::MuxVideoAudio {
                    video_size,
                    audio_url,
                    audio_size,
                }),
            )
        }
        other => (probed_size, other),
    }
}

fn temp_part_path(output_path: &Path, suffix: &str) -> PathBuf {
    let mut os = output_path.as_os_str().to_os_string();
    os.push(format!(".{suffix}"));
    PathBuf::from(os)
}

fn ffmpeg_asset(os: &str, architecture: &str) -> Option<(&'static str, &'static str)> {
    match (os, architecture) {
        ("linux", "x86_64") => Some((
            "linux-x64",
            "e7e7fb30477f717e6f55f9180a70386c62677ef8a4d4d1a5d948f4098aa3eb99",
        )),
        ("linux", "aarch64") => Some((
            "linux-arm64",
            "6bb182d0d75d23028db82e9e4f723ca69b853d055698486e6984ddb2c06fb8ce",
        )),
        ("windows", "x86_64") => Some((
            "win32-x64",
            "04e1307997530f9cf2fe35cba2ca7e8875ca91da02f89d6c7243df819c94ad00",
        )),
        ("macos", "x86_64") => Some((
            "darwin-x64",
            "ebdddc936f61e14049a2d4b549a412b8a40deeff6540e58a9f2a2da9e6b18894",
        )),
        ("macos", "aarch64") => Some((
            "darwin-arm64",
            "a90e3db6a3fd35f6074b013f948b1aa45b31c6375489d39e572bea3f18336584",
        )),
        _ => None,
    }
}

async fn check_ffmpeg_binary(path: &Path) -> Result<(), String> {
    let mut command = tokio::process::Command::new(path);
    command
        .arg("-version")
        .kill_on_drop(true)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x08000000);
    let status = tokio::time::timeout(std::time::Duration::from_secs(10), command.status())
        .await
        .map_err(|_| "FFmpeg error: version check timed out.".to_string())?
        .map_err(|error| format!("FFmpeg error: {error}"))?;
    if !status.success() {
        return Err("FFmpeg error: version check failed.".into());
    }
    Ok(())
}

fn safe_ffmpeg_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }
    std::path::absolute(path).unwrap_or_else(|_| Path::new(".").join(path))
}

async fn run_ffmpeg_mux(
    ffmpeg: &Path,
    video_path: &Path,
    audio_path: &Path,
    output_path: &Path,
) -> Result<(), String> {
    let mut cmd = tokio::process::Command::new(ffmpeg);
    cmd.kill_on_drop(true)
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
        .arg("-i")
        .arg(safe_ffmpeg_path(video_path))
        .arg("-i")
        .arg(safe_ffmpeg_path(audio_path))
        .arg("-c")
        .arg("copy")
        .arg("-movflags")
        .arg("+faststart")
        .args(["-f", "mp4"])
        .arg(safe_ffmpeg_path(output_path));

    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);

    let output = cmd
        .output()
        .await
        .map_err(|e| format!("FFmpeg error: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("FFmpeg mux failed: {stderr}"));
    }
    Ok(())
}

async fn run_ffmpeg_mp3(
    ffmpeg: &Path,
    audio_path: &Path,
    output_path: &Path,
    bitrate_kbps: u32,
) -> Result<(), String> {
    let clamped_bitrate = bitrate_kbps.clamp(32, 320);
    let mut cmd = tokio::process::Command::new(ffmpeg);
    cmd.kill_on_drop(true)
        .args(["-nostdin", "-hide_banner", "-loglevel", "error", "-y"])
        .arg("-i")
        .arg(safe_ffmpeg_path(audio_path))
        .arg("-vn")
        .arg("-c:a")
        .arg("libmp3lame")
        .arg("-b:a")
        .arg(format!("{clamped_bitrate}k"))
        .args(["-f", "mp3"])
        .arg(safe_ffmpeg_path(output_path));

    #[cfg(target_os = "windows")]
    cmd.creation_flags(0x08000000);

    let output = cmd
        .output()
        .await
        .map_err(|e| format!("FFmpeg error: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("FFmpeg MP3 conversion failed: {stderr}"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn download_companion_stream(
    client: reqwest::Client,
    disk_manager: Arc<DiskManager>,
    config: Arc<ConfigManager>,
    task: Arc<Task>,
    url: String,
    target_path: PathBuf,
    total_size: u64,
    cancellation_token: CancellationToken,
) -> Result<(), EngineError> {
    if total_size > 0 {
        disk_manager.allocate_file(&target_path, total_size).await?;
    } else {
        let mut f = disk_manager.open_for_write(&target_path).await?;
        disk_manager.flush(&mut f).await?;
    }

    let end_byte = if total_size > 0 { total_size - 1 } else { 0 };
    let seg = Arc::new(DownloadSegment::new(999, 0, end_byte));

    let max_retries = config.config().max_retries.max(1);
    let mut attempt = 0;

    loop {
        if cancellation_token.is_cancelled() {
            return Ok(());
        }

        let bytes_before = seg.downloaded_bytes.load(Ordering::Relaxed);
        let referer = task.referer();
        let task_headers = task.headers();
        let task_cookies = task.cookies();
        let request = stream_request(
            &client,
            &url,
            referer.as_deref(),
            stream_user_agent(&url),
            &task_headers,
            task_cookies.as_deref(),
        );
        let result = download_to_path(
            request,
            &disk_manager,
            &config,
            &task,
            &target_path,
            &seg,
            &cancellation_token,
            1,
        )
        .await;

        match result {
            Ok(()) => return Ok(()),
            Err(err) => {
                if cancellation_token.is_cancelled() {
                    return Ok(());
                }
                let bytes_after = seg.downloaded_bytes.load(Ordering::Relaxed);
                if bytes_after > bytes_before {
                    attempt = 0;
                    if matches!(err, EngineError::IncompleteSegment { .. }) {
                        continue;
                    }
                } else {
                    attempt += 1;
                    if attempt > max_retries {
                        return Err(err);
                    }
                }
                let backoff_ms = (200 * (1 << attempt.min(5))).min(5000);
                tokio::select! {
                    _ = cancellation_token.cancelled() => return Ok(()),
                    _ = tokio::time::sleep(tokio::time::Duration::from_millis(backoff_ms)) => {}
                }
            }
        }
    }
}

fn extract_query_u64(url_str: &str, key: &str) -> Option<u64> {
    let parsed = reqwest::Url::parse(url_str).ok()?;
    for (k, v) in parsed.query_pairs() {
        if k == key {
            return v.trim().parse::<u64>().ok();
        }
    }
    None
}

pub fn extract_youtube_video_id(url_str: &str) -> Option<String> {
    let parsed = reqwest::Url::parse(url_str).ok()?;
    let host = parsed.host_str()?.to_lowercase();

    if host == "youtu.be" {
        let mut segs = parsed.path_segments()?;
        let id = segs.next()?.trim();
        if !id.is_empty() {
            return Some(id.to_string());
        }
        return None;
    }

    if host == "youtube.com" || host == "www.youtube.com" || host == "m.youtube.com" {
        let path = parsed.path();
        if path == "/watch" {
            for (k, v) in parsed.query_pairs() {
                if k == "v" && !v.trim().is_empty() {
                    return Some(v.trim().to_string());
                }
            }
        } else if let Some(rest) = path
            .strip_prefix("/shorts/")
            .or_else(|| path.strip_prefix("/embed/"))
            && let Some(id) = rest.split('/').next()
            && !id.trim().is_empty()
        {
            return Some(id.trim().to_string());
        }
    }

    None
}

fn ytdlp_asset(os: &str, arch: &str) -> Option<&'static str> {
    match (os, arch) {
        ("windows", "x86_64" | "aarch64") => Some("yt-dlp.exe"),
        ("linux", "x86_64") => Some("yt-dlp_linux"),
        ("linux", "aarch64") => Some("yt-dlp_linux_aarch64"),
        ("macos", "x86_64" | "aarch64") => Some("yt-dlp_macos"),
        _ => None,
    }
}

fn parse_sha256sums(contents: &str, asset: &str) -> Option<String> {
    contents.lines().find_map(|line| {
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        (name == asset).then(|| hash.to_ascii_lowercase())
    })
}

async fn check_ytdlp_binary(path: &Path) -> Result<(), String> {
    let mut command = tokio::process::Command::new(path);
    command
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    let status = command.status().await.map_err(|error| error.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("yt-dlp binary check failed.".into())
    }
}

fn parse_ytdlp_json(raw: &str) -> Result<MediaProbe, String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    let title = value
        .get("title")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("video")
        .to_string();
    let safe_title = decode_and_sanitize_filename(&title);
    let uploader = value
        .get("uploader")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let duration_secs = value
        .get("duration")
        .and_then(serde_json::Value::as_f64)
        .map(|d| d.max(0.0) as u64);

    let raw_formats = value
        .get("formats")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();

    let is_direct_http = |f: &serde_json::Value| {
        let proto = f
            .get("protocol")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        matches!(proto, "http" | "https")
            && f.get("url")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|u| u.starts_with("http://") || u.starts_with("https://"))
    };

    let extract_headers = |f: &serde_json::Value| -> Vec<(String, String)> {
        f.get("http_headers")
            .and_then(serde_json::Value::as_object)
            .map(|map| {
                map.iter()
                    .filter_map(|(k, v)| v.as_str().map(|val| (k.clone(), val.to_string())))
                    .collect()
            })
            .unwrap_or_default()
    };

    let format_size = |f: &serde_json::Value| -> u64 {
        f.get("filesize")
            .and_then(serde_json::Value::as_u64)
            .or_else(|| f.get("filesize_approx").and_then(serde_json::Value::as_u64))
            .unwrap_or(0)
    };

    let best_audio = raw_formats
        .iter()
        .filter(|f| {
            is_direct_http(f)
                && f.get("vcodec").and_then(serde_json::Value::as_str) == Some("none")
                && f.get("acodec").and_then(serde_json::Value::as_str) != Some("none")
        })
        .max_by(|a, b| {
            let abr_a = a
                .get("abr")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0);
            let abr_b = b
                .get("abr")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or(0.0);
            abr_a.total_cmp(&abr_b)
        });

    let mut formats = Vec::new();
    let mut seen_heights = Vec::new();

    let mut video_candidates: Vec<&serde_json::Value> = raw_formats
        .iter()
        .filter(|f| {
            is_direct_http(f)
                && f.get("vcodec").and_then(serde_json::Value::as_str) != Some("none")
                && f.get("height")
                    .and_then(serde_json::Value::as_u64)
                    .is_some()
        })
        .collect();
    video_candidates.sort_by(|a, b| {
        let ha = a
            .get("height")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let hb = b
            .get("height")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        hb.cmp(&ha)
    });

    for f in video_candidates {
        let Some(height) = f.get("height").and_then(serde_json::Value::as_u64) else {
            continue;
        };
        if seen_heights.contains(&height) || formats.len() >= 5 {
            continue;
        }
        let Some(url) = f.get("url").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let ext = f
            .get("ext")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("mp4");
        let has_audio = f.get("acodec").and_then(serde_json::Value::as_str) != Some("none");
        let video_size = format_size(f);
        let (audio_url, audio_size) = if has_audio {
            (None, 0)
        } else if let Some(audio) = best_audio {
            (
                audio
                    .get("url")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string),
                format_size(audio),
            )
        } else {
            (None, 0)
        };
        seen_heights.push(height);
        formats.push(MediaFormat {
            label: format!("{height}p {}", ext.to_uppercase()),
            ext: ext.to_string(),
            url: url.to_string(),
            filename: format!("{safe_title}.{ext}"),
            size_bytes: video_size.saturating_add(audio_size),
            video_size,
            audio_url,
            audio_size,
            mp3_bitrate: None,
            headers: extract_headers(f),
        });
    }

    if let Some(audio) = best_audio
        && let Some(url) = audio.get("url").and_then(serde_json::Value::as_str)
    {
        let size = format_size(audio);
        formats.push(MediaFormat {
            label: "Audio MP3".to_string(),
            ext: "mp3".to_string(),
            url: url.to_string(),
            filename: format!("{safe_title}.mp3"),
            size_bytes: size,
            video_size: 0,
            audio_url: None,
            audio_size: 0,
            mp3_bitrate: Some(192),
            headers: extract_headers(audio),
        });
    }

    if formats.is_empty() {
        return Err("No downloadable direct HTTP formats found for this URL.".into());
    }

    Ok(MediaProbe {
        title,
        uploader,
        duration_secs,
        formats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_only_supported_ffmpeg_assets() {
        for (os, arch) in [
            ("linux", "x86_64"),
            ("linux", "aarch64"),
            ("windows", "x86_64"),
            ("macos", "x86_64"),
            ("macos", "aarch64"),
        ] {
            let asset = ffmpeg_asset(os, arch);
            assert!(asset.is_some());
            if let Some((_, checksum)) = asset {
                assert_eq!(checksum.len(), 64);
                assert!(checksum.bytes().all(|byte| byte.is_ascii_hexdigit()));
            }
        }
        assert!(ffmpeg_asset("windows", "aarch64").is_none());
        assert!(ffmpeg_asset("unknown", "x86_64").is_none());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn ffmpeg_install_verifies_before_publishing_and_reuses_local_binary()
    -> Result<(), Box<dyn std::error::Error>> {
        use sha2::{Digest, Sha256};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let directory = std::env::temp_dir().join(format!("rdm_ffmpeg_install_{}", Uuid::new_v4()));
        tokio::fs::create_dir_all(directory.join("bin")).await?;
        let module = Arc::new(MultimediaModule::new(
            reqwest::Client::new(),
            Arc::new(ConfigManager::from_config(
                rdm_config::EngineConfig::default().with_state_dir(directory.clone()),
            )),
            Arc::new(DiskManager::new()),
        ));
        let binary = b"#!/bin/sh\nexit 0\n";
        let checksum = hex::encode(Sha256::digest(binary));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let requests = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let request_count = Arc::clone(&requests);
        let server = tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await?;
                let mut request = [0; 4096];
                let length = socket.read(&mut request).await?;
                request_count.fetch_add(1, Ordering::Relaxed);
                let request = String::from_utf8_lossy(&request[..length]);
                let (status, body): (&str, &[u8]) = if request.contains("/missing/") {
                    ("404 Not Found", b"missing")
                } else if request.contains("/ffmpeg-") {
                    ("200 OK", binary)
                } else {
                    ("200 OK", b"license and source information")
                };
                socket
                    .write_all(
                        format!(
                            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                        .as_bytes(),
                    )
                    .await?;
                socket.write_all(body).await?;
            }
            #[allow(unreachable_code)]
            Ok::<(), std::io::Error>(())
        });
        let temporary = directory.join("bin/download.part");
        let destination = directory.join("bin/ffmpeg");
        let base = format!("http://{address}");
        assert!(
            module
                .install_ffmpeg_binary(
                    &format!("{base}/missing"),
                    "test",
                    &checksum,
                    &temporary,
                    &destination
                )
                .await
                .is_err()
        );
        assert!(!tokio::fs::try_exists(&destination).await?);
        let invalid = module
            .install_ffmpeg_binary(&base, "test", &"0".repeat(64), &temporary, &destination)
            .await;
        assert!(matches!(invalid, Err(error) if error.contains("SHA-256")));
        assert!(!tokio::fs::try_exists(&destination).await?);
        tokio::fs::remove_file(&temporary).await?;
        module
            .install_ffmpeg_binary(&base, "test", &checksum, &temporary, &destination)
            .await?;
        assert_eq!(tokio::fs::read(&destination).await?, binary);
        assert!(tokio::fs::try_exists(destination.with_extension("LICENSE")).await?);
        assert!(!tokio::fs::try_exists(&temporary).await?);
        let previous_count = requests.load(Ordering::Relaxed);
        let (first, second) = tokio::join!(module.ensure_ffmpeg(), module.ensure_ffmpeg());
        assert_eq!(first?, destination);
        assert_eq!(second?, destination);
        assert_eq!(
            *module.subscribe_ffmpeg_status().borrow(),
            FfmpegStatus::Ready
        );
        assert_eq!(requests.load(Ordering::Relaxed), previous_count);
        server.abort();
        tokio::fs::remove_dir_all(directory).await?;
        Ok(())
    }

    #[tokio::test]
    async fn empty_staged_output_is_rejected() -> std::io::Result<()> {
        let path = std::env::temp_dir().join(format!("rdm_empty_{}.part", Uuid::new_v4()));
        tokio::fs::write(&path, []).await?;
        let result = validate_staging(&path).await;
        tokio::fs::remove_file(path).await?;
        assert!(matches!(result, Err(reason) if reason.contains("archivo vacío")));
        Ok(())
    }

    #[test]
    fn selects_ytdlp_assets_and_parses_sha256sums_and_json() {
        assert_eq!(ytdlp_asset("windows", "x86_64"), Some("yt-dlp.exe"));
        assert_eq!(ytdlp_asset("linux", "x86_64"), Some("yt-dlp_linux"));
        assert_eq!(
            ytdlp_asset("linux", "aarch64"),
            Some("yt-dlp_linux_aarch64")
        );
        assert_eq!(ytdlp_asset("macos", "aarch64"), Some("yt-dlp_macos"));
        assert_eq!(ytdlp_asset("freebsd", "x86_64"), None);

        let sums = "aaaa1111  yt-dlp_linux\nbbbb2222  yt-dlp.exe\n";
        assert_eq!(
            parse_sha256sums(sums, "yt-dlp.exe"),
            Some("bbbb2222".to_string())
        );

        let json = r#"{
            "title": "Sample Video",
            "uploader": "Channel",
            "duration": 120,
            "formats": [
                {"ext": "mp4", "vcodec": "avc1", "acodec": "none", "height": 1080, "url": "https://cdn.example/v1080.mp4", "filesize": 5000, "protocol": "https"},
                {"ext": "m4a", "vcodec": "none", "acodec": "mp4a", "abr": 128, "url": "https://cdn.example/a128.m4a", "filesize": 1000, "protocol": "https"}
            ]
        }"#;
        let probe = parse_ytdlp_json(json).expect("valid yt-dlp json");
        assert_eq!(probe.title, "Sample Video");
        assert_eq!(probe.uploader.as_deref(), Some("Channel"));
        assert_eq!(probe.duration_secs, Some(120));
        assert!(
            probe
                .formats
                .iter()
                .any(|f| f.label.contains("1080p") && f.audio_url.is_some())
        );
        assert!(probe.formats.iter().any(|f| f.mp3_bitrate.is_some()));
    }
}
