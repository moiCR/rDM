use std::{
    path::Path,
    sync::{Arc, atomic::Ordering},
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use rdm_config::ConfigManager;
use tokio_util::sync::CancellationToken;

use crate::{
    disk::DiskManager,
    error::EngineError,
    task::{DownloadSegment, SegmentStatus, Task},
};

const REQUEST_HEADERS_TIMEOUT: Duration = Duration::from_secs(30);
const CHUNK_STALL_TIMEOUT: Duration = Duration::from_secs(20);

pub(super) fn apply_custom_headers(
    mut request: reqwest::RequestBuilder,
    headers: &[(String, String)],
    cookies: Option<&str>,
) -> reqwest::RequestBuilder {
    for (name, value) in headers {
        let trimmed_name = name.trim();
        if trimmed_name.eq_ignore_ascii_case("range") || trimmed_name.eq_ignore_ascii_case("host") {
            continue;
        }
        if let (Ok(header_name), Ok(header_value)) = (
            reqwest::header::HeaderName::from_bytes(trimmed_name.as_bytes()),
            reqwest::header::HeaderValue::from_str(value),
        ) {
            request = request.header(header_name, header_value);
        }
    }
    if let Some(cookie_header) = cookies
        && !cookie_header.trim().is_empty()
        && let Ok(value) = reqwest::header::HeaderValue::from_str(cookie_header.trim())
    {
        request = request.header(reqwest::header::COOKIE, value);
    }
    request
}

pub(super) fn stream_request(
    client: &reqwest::Client,
    url: &str,
    referer: Option<&str>,
    user_agent: Option<&str>,
    headers: &[(String, String)],
    cookies: Option<&str>,
) -> reqwest::RequestBuilder {
    let mut request = client.get(url);
    if let Some(user_agent) = user_agent {
        request = request.header(reqwest::header::USER_AGENT, user_agent);
    } else if let Some(referer) = resolve_referer(url, referer)
        && let Ok(value) = reqwest::header::HeaderValue::from_str(&referer)
    {
        request = request.header(reqwest::header::REFERER, value);
    }
    apply_custom_headers(request, headers, cookies)
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn download_to_path(
    request: reqwest::RequestBuilder,
    disk_manager: &Arc<DiskManager>,
    config: &Arc<ConfigManager>,
    task: &Arc<Task>,
    target_path: &Path,
    segment: &Arc<DownloadSegment>,
    cancellation_token: &CancellationToken,
    active_segment_count: usize,
) -> Result<(), EngineError> {
    download_to_path_with_timeouts(
        request,
        disk_manager,
        config,
        task,
        target_path,
        segment,
        cancellation_token,
        active_segment_count,
        REQUEST_HEADERS_TIMEOUT,
        CHUNK_STALL_TIMEOUT,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn download_to_path_with_timeouts(
    mut request: reqwest::RequestBuilder,
    disk_manager: &Arc<DiskManager>,
    config: &Arc<ConfigManager>,
    task: &Arc<Task>,
    target_path: &Path,
    segment: &Arc<DownloadSegment>,
    cancellation_token: &CancellationToken,
    active_segment_count: usize,
    headers_timeout: Duration,
    chunk_timeout: Duration,
) -> Result<(), EngineError> {
    segment.set_status(SegmentStatus::Downloading);

    let mut file = disk_manager.open_for_write(target_path).await?;
    let downloaded = segment.downloaded_bytes.load(Ordering::Relaxed);
    let mut current_offset = segment.start_byte + downloaded;

    if segment.end_byte > 0 && current_offset > segment.end_byte {
        segment.set_status(SegmentStatus::Completed);
        return Ok(());
    }

    if segment.end_byte > 0 {
        request = request.header(
            reqwest::header::RANGE,
            format!("bytes={current_offset}-{}", segment.end_byte),
        );
    } else if current_offset > 0 {
        request = request.header(reqwest::header::RANGE, format!("bytes={current_offset}-"));
    }

    let response = tokio::select! {
        biased;
        _ = cancellation_token.cancelled() => return Ok(()),
        result = tokio::time::timeout(headers_timeout, request.send()) => match result {
            Ok(Ok(res)) => res,
            Ok(Err(err)) => return Err(err.into()),
            Err(_) => return Err(EngineError::StreamTimeout),
        }
    };
    let status = response.status();

    if !status.is_success() && status != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(EngineError::HttpStatus(status));
    }

    if current_offset > 0 && status != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(EngineError::HttpStatus(status));
    }

    let mut stream = response.bytes_stream();
    let mut rate_window_start = Instant::now();
    let mut rate_window_bytes: u64 = 0;

    loop {
        let next_chunk = tokio::select! {
            biased;
            _ = cancellation_token.cancelled() => {
                let _ = disk_manager.flush(&mut file).await;
                return Ok(());
            }
            result = tokio::time::timeout(chunk_timeout, stream.next()) => match result {
                Ok(item) => item,
                Err(_) => {
                    let _ = disk_manager.flush(&mut file).await;
                    return Err(EngineError::StreamTimeout);
                }
            }
        };
        let Some(chunk_result) = next_chunk else {
            break;
        };

        if segment.end_byte > 0 && current_offset > segment.end_byte {
            break;
        }

        let chunk = match chunk_result {
            Ok(chunk) => chunk,
            Err(err) => {
                let _ = disk_manager.flush(&mut file).await;
                return Err(err.into());
            }
        };
        let write_slice = if segment.end_byte > 0 {
            let remaining = (segment.end_byte + 1).saturating_sub(current_offset) as usize;
            let take_len = chunk.len().min(remaining);
            &chunk[..take_len]
        } else {
            &chunk[..]
        };

        if write_slice.is_empty() {
            break;
        }

        disk_manager
            .write_at(&mut file, current_offset, write_slice)
            .await?;

        let bytes_written = write_slice.len() as u64;
        current_offset += bytes_written;
        segment
            .downloaded_bytes
            .fetch_add(bytes_written, Ordering::Relaxed);
        task.downloaded_bytes
            .fetch_add(bytes_written, Ordering::Relaxed);

        let max_speed_global = config.config().max_speed_bytes_per_sec;
        let max_speed_task = task.max_speed_bytes_per_sec();
        let effective_speed = match (max_speed_global, max_speed_task) {
            (0, 0) => 0,
            (0, task_limit) => task_limit,
            (global_limit, 0) => global_limit,
            (global_limit, task_limit) => global_limit.min(task_limit),
        };
        if effective_speed > 0 {
            rate_window_bytes += bytes_written;
            let per_worker_speed = (effective_speed / active_segment_count.max(1) as u64).max(1024);
            let elapsed = rate_window_start.elapsed();
            let expected_duration = std::time::Duration::from_secs_f64(
                rate_window_bytes as f64 / per_worker_speed as f64,
            );
            if expected_duration > elapsed {
                let sleep_time = expected_duration - elapsed;
                if sleep_time > std::time::Duration::from_millis(5) {
                    tokio::select! {
                        _ = cancellation_token.cancelled() => return Ok(()),
                        _ = tokio::time::sleep(sleep_time) => {}
                    }
                    rate_window_start = Instant::now();
                    rate_window_bytes = 0;
                }
            } else if elapsed >= std::time::Duration::from_millis(500) {
                rate_window_start = Instant::now();
                rate_window_bytes = 0;
            }
        }

        if segment.end_byte > 0 && current_offset > segment.end_byte {
            break;
        }
    }

    disk_manager.flush(&mut file).await?;

    if segment.end_byte > 0 {
        let actual = segment.downloaded_bytes.load(Ordering::Relaxed);
        let expected = segment.total_bytes();
        if actual < expected {
            return Err(EngineError::IncompleteSegment { expected, actual });
        }
    }

    segment.set_status(SegmentStatus::Completed);
    Ok(())
}

pub(super) fn resolve_referer(url_str: &str, custom_referer: Option<&str>) -> Option<String> {
    if let Some(r) = custom_referer {
        return Some(r.to_string());
    }

    if let Ok(parsed_url) = reqwest::Url::parse(url_str)
        && let Some(host) = parsed_url.host_str()
    {
        let scheme = parsed_url.scheme();
        return Some(format!("{scheme}://{host}/"));
    }

    None
}
pub(crate) fn decode_and_sanitize_filename(raw_name: &str) -> String {
    let replaced_plus = raw_name.replace('+', " ");
    let decoded = percent_encoding::percent_decode_str(&replaced_plus)
        .decode_utf8_lossy()
        .into_owned();

    let last_segment = decoded
        .split(['/', '\\'])
        .rfind(|segment| !segment.trim().is_empty())
        .unwrap_or("");

    let sanitized: String = last_segment
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{202A}'..='\u{202E}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{200E}'
                    | '\u{200F}'
                    | '\u{061C}'
            )
        })
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();

    let normalized: String = sanitized.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = normalized.trim().trim_end_matches(['.', ' ']);

    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return "download.bin".to_string();
    }

    let stem_before_dot = trimmed.split('.').next().unwrap_or(trimmed);
    let is_windows_reserved = matches!(
        stem_before_dot.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );

    let safe = if is_windows_reserved {
        format!("_{trimmed}")
    } else {
        trimmed.to_string()
    };

    if safe.chars().count() <= 200 {
        return safe;
    }

    if let Some((stem, ext)) = safe.rsplit_once('.')
        && !stem.is_empty()
        && !ext.is_empty()
        && ext.chars().count() + 1 < 200
    {
        let keep = 200 - ext.chars().count() - 1;
        let prefix: String = stem.chars().take(keep).collect();
        return format!("{prefix}.{ext}");
    }
    safe.chars().take(200).collect()
}
pub(super) fn extract_file_name_from_url(url_str: &str) -> String {
    if let Ok(parsed_url) = reqwest::Url::parse(url_str)
        && let Some(mut segments) = parsed_url.path_segments()
        && let Some(file_name) = segments.rfind(|s| !s.is_empty())
    {
        return decode_and_sanitize_filename(file_name);
    }
    "download.bin".to_string()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicUsize;

    use rdm_config::EngineConfig;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use uuid::Uuid;

    use super::*;

    fn parse_range_start(request: &str) -> Option<usize> {
        for line in request.lines() {
            let lower = line.to_ascii_lowercase();
            if let Some(rest) = lower.strip_prefix("range: bytes=") {
                let start = rest.split('-').next()?.trim();
                return start.parse::<usize>().ok();
            }
        }
        None
    }

    #[tokio::test]
    async fn stalled_stream_times_out_flushes_and_resumes_cleanly()
    -> Result<(), Box<dyn std::error::Error>> {
        let payload = b"0123456789abcdef".to_vec();
        let split_at = 8usize;
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let connection_count = Arc::new(AtomicUsize::new(0));
        let conn_ref = Arc::clone(&connection_count);
        let payload_ref = payload.clone();

        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let conn_index = conn_ref.fetch_add(1, Ordering::SeqCst);
                let data = payload_ref.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let Ok(read) = socket.read(&mut buf).await else {
                        return;
                    };
                    let req = String::from_utf8_lossy(&buf[..read]);
                    let start = parse_range_start(&req).unwrap_or(0);
                    let total = data.len();
                    if conn_index == 0 {
                        let partial = &data[start..split_at];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                            total - start,
                            start,
                            total - 1,
                            total
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(partial).await;
                        let _ = socket.flush().await;
                        tokio::time::sleep(Duration::from_secs(10)).await;
                    } else {
                        let remaining = &data[start..];
                        let header = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {}-{}/{}\r\nConnection: close\r\n\r\n",
                            remaining.len(),
                            start,
                            total - 1,
                            total
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(remaining).await;
                        let _ = socket.flush().await;
                    }
                });
            }
        });

        let temp_dir = std::env::temp_dir().join(format!("rdm_stall_test_{}", Uuid::new_v4()));
        tokio::fs::create_dir_all(&temp_dir).await?;
        let target = temp_dir.join("file.bin");
        let cfg = EngineConfig::new(
            1,
            temp_dir.clone(),
            temp_dir.join("state"),
            "rDM-test".to_string(),
        );
        let config_mgr = Arc::new(ConfigManager::from_config(cfg));
        let disk_mgr = Arc::new(DiskManager::new());
        let url = format!("http://{addr}/file.bin");
        let task = Arc::new(Task::new(
            Uuid::new_v4(),
            url.clone(),
            target.clone(),
            payload.len() as u64,
            1,
            None,
        ));
        let segment = Arc::new(DownloadSegment::new(0, 0, payload.len() as u64 - 1));
        let client = reqwest::Client::new();
        let token = CancellationToken::new();

        let first = download_to_path_with_timeouts(
            client.get(&url),
            &disk_mgr,
            &config_mgr,
            &task,
            &target,
            &segment,
            &token,
            1,
            Duration::from_secs(5),
            Duration::from_millis(200),
        )
        .await;
        assert!(matches!(first, Err(EngineError::StreamTimeout)));
        assert_eq!(
            segment.downloaded_bytes.load(Ordering::Relaxed),
            split_at as u64
        );

        let second = download_to_path_with_timeouts(
            client.get(&url),
            &disk_mgr,
            &config_mgr,
            &task,
            &target,
            &segment,
            &token,
            1,
            Duration::from_secs(5),
            Duration::from_secs(2),
        )
        .await;
        assert!(second.is_ok());
        assert_eq!(segment.status(), SegmentStatus::Completed);
        assert_eq!(tokio::fs::read(&target).await?, payload);

        server.abort();
        let _ = tokio::fs::remove_dir_all(&temp_dir).await;
        Ok(())
    }

    #[tokio::test]
    async fn stalled_stream_exits_promptly_on_cancellation()
    -> Result<(), Box<dyn std::error::Error>> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;

        let server = tokio::spawn(async move {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut buf = [0u8; 4096];
            let Ok(_) = socket.read(&mut buf).await else {
                return;
            };
            let header = "HTTP/1.1 206 Partial Content\r\nContent-Length: 100\r\nContent-Range: bytes 0-99/100\r\nConnection: close\r\n\r\nabcd";
            let _ = socket.write_all(header.as_bytes()).await;
            let _ = socket.flush().await;
            tokio::time::sleep(Duration::from_secs(10)).await;
        });

        let temp_dir = std::env::temp_dir().join(format!("rdm_cancel_stall_{}", Uuid::new_v4()));
        tokio::fs::create_dir_all(&temp_dir).await?;
        let target = temp_dir.join("file.bin");
        let cfg = EngineConfig::new(
            1,
            temp_dir.clone(),
            temp_dir.join("state"),
            "rDM-test".to_string(),
        );
        let config_mgr = Arc::new(ConfigManager::from_config(cfg));
        let disk_mgr = Arc::new(DiskManager::new());
        let url = format!("http://{addr}/file.bin");
        let task = Arc::new(Task::new(
            Uuid::new_v4(),
            url.clone(),
            target.clone(),
            100,
            1,
            None,
        ));
        let segment = Arc::new(DownloadSegment::new(0, 0, 99));
        let client = reqwest::Client::new();
        let token = CancellationToken::new();
        let cancel_trigger = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(80)).await;
            cancel_trigger.cancel();
        });

        let started = Instant::now();
        let result = download_to_path_with_timeouts(
            client.get(&url),
            &disk_mgr,
            &config_mgr,
            &task,
            &target,
            &segment,
            &token,
            1,
            Duration::from_secs(5),
            Duration::from_secs(10),
        )
        .await;
        assert!(result.is_ok());
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(segment.downloaded_bytes.load(Ordering::Relaxed), 4);

        server.abort();
        let _ = tokio::fs::remove_dir_all(&temp_dir).await;
        Ok(())
    }

    #[test]
    fn sanitize_filename_blocks_traversal_reserved_names_and_bidi() {
        assert_eq!(decode_and_sanitize_filename("../../etc/passwd"), "passwd");
        assert_eq!(
            decode_and_sanitize_filename("..\\..\\windows\\system32\\cmd.exe"),
            "cmd.exe"
        );
        assert_eq!(decode_and_sanitize_filename("CON.txt"), "_CON.txt");
        assert_eq!(decode_and_sanitize_filename("nul"), "_nul");
        assert_eq!(decode_and_sanitize_filename("com1.tar.gz"), "_com1.tar.gz");
        assert_eq!(decode_and_sanitize_filename("file.exe...  "), "file.exe");
        assert_eq!(
            decode_and_sanitize_filename("report\u{202E}gpj.exe"),
            "reportgpj.exe"
        );
        assert_eq!(decode_and_sanitize_filename(".."), "download.bin");
        assert_eq!(decode_and_sanitize_filename("."), "download.bin");
        assert_eq!(decode_and_sanitize_filename("   "), "download.bin");

        let long_name = format!("{}.zip", "a".repeat(250));
        let clamped = decode_and_sanitize_filename(&long_name);
        assert!(clamped.chars().count() <= 200);
        assert!(clamped.ends_with(".zip"));
    }
}
