use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
};
use uuid::Uuid;

use crate::{
    Core,
    engine::{normalize_post_process, sanitize_filename},
    error::EngineError,
    task::PostProcessAction,
};

const MAX_CONCURRENT_CONNECTIONS: usize = 32;
const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_HEADER_BYTES: usize = 16_384;
const MAX_BODY_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterceptedDownload {
    pub id: Uuid,
    pub url: String,
    pub file_name: String,
    pub total_size: u64,
    pub content_type: Option<String>,
    pub supports_ranges: bool,
    pub referer: Option<String>,
    pub cookies: Option<String>,
    pub connections: usize,
    pub download_dir: PathBuf,
    pub category_id: Option<String>,
    pub post_process: Option<PostProcessAction>,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct ExtensionDownloadRequest {
    pub url: String,
    pub filename: Option<String>,
    pub referer: Option<String>,
    #[serde(default)]
    pub cookies: Option<String>,
    pub connections: Option<usize>,
    pub video_size: Option<u64>,
    pub audio_url: Option<String>,
    pub audio_size: Option<u64>,
    pub mp3_bitrate: Option<u32>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ExtensionDownloadResponse {
    pub status: String,
    pub id: Uuid,
    pub file_name: String,
    pub total_size: u64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct PingResponse {
    pub status: String,
    pub version: String,
    pub name: String,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct YouTubeFormatsResponse {
    pub status: String,
    pub formats: Vec<crate::engine::YouTubeFormat>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ErrorResponse {
    pub status: String,
    pub message: String,
}

struct ParsedRequest {
    method: String,
    path: String,
    host: Option<String>,
    origin: Option<String>,
    sec_fetch_site: Option<String>,
    content_type: Option<String>,
    body: Vec<u8>,
}

enum ParseError {
    BadRequest,
    PayloadTooLarge,
}

pub async fn run_server(core: Arc<Core>) -> Result<(), EngineError> {
    let config = core.config().config();
    if !config.server_enabled {
        return Ok(());
    }

    let bind_address = format!("127.0.0.1:{}", config.server_port);
    let listener = TcpListener::bind(&bind_address).await?;
    let semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_CONNECTIONS));

    loop {
        let (stream, _) = match listener.accept().await {
            Ok(conn) => conn,
            Err(_) => continue,
        };

        let Ok(permit) = Arc::clone(&semaphore).try_acquire_owned() else {
            drop(stream);
            continue;
        };

        let core_clone = Arc::clone(&core);
        tokio::spawn(async move {
            let _permit = permit;
            let _ = handle_connection(stream, core_clone).await;
        });
    }
}

async fn handle_connection(mut stream: TcpStream, core: Arc<Core>) -> Result<(), EngineError> {
    let parsed =
        match tokio::time::timeout(REQUEST_READ_TIMEOUT, parse_http_request(&mut stream)).await {
            Ok(Ok(req)) => req,
            Ok(Err(ParseError::PayloadTooLarge)) => {
                send_json_response(
                    &mut stream,
                    413,
                    None,
                    &ErrorResponse {
                        status: "error".to_string(),
                        message: "Payload Too Large".to_string(),
                    },
                )
                .await?;
                return Ok(());
            }
            Ok(Err(ParseError::BadRequest)) | Err(_) => {
                send_json_response(
                    &mut stream,
                    400,
                    None,
                    &ErrorResponse {
                        status: "error".to_string(),
                        message: "Bad Request".to_string(),
                    },
                )
                .await?;
                return Ok(());
            }
        };

    if !is_loopback_host(parsed.host.as_deref())
        || !is_allowed_origin(parsed.origin.as_deref())
        || is_blocked_fetch_site(parsed.sec_fetch_site.as_deref(), parsed.origin.as_deref())
    {
        send_json_response(
            &mut stream,
            403,
            None,
            &ErrorResponse {
                status: "error".to_string(),
                message: "Forbidden".to_string(),
            },
        )
        .await?;
        return Ok(());
    }

    let allowed_origin = parsed.origin.as_deref();

    if parsed.method == "OPTIONS" {
        send_cors_preflight(&mut stream, allowed_origin).await?;
        return Ok(());
    }

    match (parsed.method.as_str(), parsed.path.as_str()) {
        ("GET", "/api/v1/ping") | ("GET", "/ping") => {
            let response = PingResponse {
                status: "ok".to_string(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                name: "rDM".to_string(),
            };
            send_json_response(&mut stream, 200, allowed_origin, &response).await?;
        }
        ("GET", path) if path.starts_with("/api/v1/youtube?v=") => {
            let video_id = path.trim_start_matches("/api/v1/youtube?v=").trim();
            if !is_valid_youtube_video_id(video_id) {
                send_json_response(
                    &mut stream,
                    400,
                    allowed_origin,
                    &ErrorResponse {
                        status: "error".to_string(),
                        message: "Invalid YouTube video ID".to_string(),
                    },
                )
                .await?;
                return Ok(());
            }
            match core.engine().resolve_youtube_formats(video_id).await {
                Ok(formats) => {
                    let response = YouTubeFormatsResponse {
                        status: "ok".to_string(),
                        formats,
                    };
                    send_json_response(&mut stream, 200, allowed_origin, &response).await?;
                }
                Err(err) => {
                    send_json_response(
                        &mut stream,
                        500,
                        allowed_origin,
                        &ErrorResponse {
                            status: "error".to_string(),
                            message: err.to_string(),
                        },
                    )
                    .await?;
                }
            }
        }
        ("POST", "/api/v1/download") | ("POST", "/download") => {
            if !is_json_content_type(parsed.content_type.as_deref()) {
                send_json_response(
                    &mut stream,
                    415,
                    allowed_origin,
                    &ErrorResponse {
                        status: "error".to_string(),
                        message: "Content-Type must be application/json".to_string(),
                    },
                )
                .await?;
                return Ok(());
            }

            let download_req: ExtensionDownloadRequest = match serde_json::from_slice(&parsed.body)
            {
                Ok(req) => req,
                Err(err) => {
                    send_json_response(
                        &mut stream,
                        400,
                        allowed_origin,
                        &ErrorResponse {
                            status: "error".to_string(),
                            message: format!("Invalid JSON: {err}"),
                        },
                    )
                    .await?;
                    return Ok(());
                }
            };

            let trimmed_url = download_req.url.trim().to_string();
            if trimmed_url.is_empty() || !is_valid_http_url(&trimmed_url) {
                send_json_response(
                    &mut stream,
                    400,
                    allowed_origin,
                    &ErrorResponse {
                        status: "error".to_string(),
                        message: "Invalid download URL".to_string(),
                    },
                )
                .await?;
                return Ok(());
            }

            let sanitized_audio_url = match download_req.audio_url.as_deref().map(str::trim) {
                Some(raw) if !raw.is_empty() => {
                    if !is_valid_http_url(raw) {
                        send_json_response(
                            &mut stream,
                            400,
                            allowed_origin,
                            &ErrorResponse {
                                status: "error".to_string(),
                                message: "Invalid audio URL".to_string(),
                            },
                        )
                        .await?;
                        return Ok(());
                    }
                    Some(raw.to_string())
                }
                _ => None,
            };

            let validated_referer = sanitize_referer(download_req.referer.as_deref());
            let validated_cookies = sanitize_cookies(download_req.cookies.as_deref());
            let probe_result = core
                .engine()
                .probe_with_headers(
                    &trimmed_url,
                    validated_referer.as_deref(),
                    &[],
                    validated_cookies.as_deref(),
                )
                .await;

            let requested_name = download_req
                .filename
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(sanitize_filename);

            let mut explicit_post_process = if let Some(audio_url) = sanitized_audio_url {
                Some(PostProcessAction::MuxVideoAudio {
                    video_size: download_req.video_size.unwrap_or(0),
                    audio_url,
                    audio_size: download_req.audio_size.unwrap_or(0),
                })
            } else {
                download_req
                    .mp3_bitrate
                    .map(|bitrate_kbps| PostProcessAction::ConvertMp3 { bitrate_kbps })
            };

            if explicit_post_process.is_none() {
                explicit_post_process = core
                    .engine()
                    .infer_post_process(
                        &trimmed_url,
                        requested_name.as_deref(),
                        validated_referer.as_deref(),
                    )
                    .await;
            }

            let (final_url, file_name, probed_size, content_type, supports_ranges, probed_post) =
                match probe_result {
                    Ok(probe) => {
                        let resolved_name = requested_name.unwrap_or(probe.file_name);
                        (
                            probe.url,
                            resolved_name,
                            probe.total_size,
                            probe.content_type,
                            probe.supports_ranges,
                            probe.post_process,
                        )
                    }
                    Err(_) => {
                        let fallback_name = requested_name
                            .unwrap_or_else(|| fallback_filename_from_url(&trimmed_url));
                        (trimmed_url, fallback_name, 0, None, true, None)
                    }
                };

            let (total_size, final_post_process) =
                normalize_post_process(probed_size, explicit_post_process.or(probed_post));

            let cfg = core.config().config();
            let connections = if supports_ranges {
                download_req
                    .connections
                    .unwrap_or(cfg.default_connections)
                    .clamp(1, 32)
            } else {
                1
            };

            let matched_category = cfg.categories.match_filename(&file_name);
            let download_dir = matched_category
                .map(|cat| cat.directory.clone())
                .unwrap_or_else(|| cfg.download_dir.clone());
            let category_id = matched_category.map(|cat| cat.id.clone());

            let intercept_id = Uuid::new_v4();
            let intercepted = InterceptedDownload {
                id: intercept_id,
                url: final_url,
                file_name: file_name.clone(),
                total_size,
                content_type,
                supports_ranges,
                referer: validated_referer,
                cookies: validated_cookies,
                connections,
                download_dir,
                category_id,
                post_process: final_post_process,
            };

            core.notify_intercepted(intercepted);

            let response = ExtensionDownloadResponse {
                status: "ok".to_string(),
                id: intercept_id,
                file_name,
                total_size,
            };
            send_json_response(&mut stream, 200, allowed_origin, &response).await?;
        }
        _ => {
            send_json_response(
                &mut stream,
                404,
                allowed_origin,
                &ErrorResponse {
                    status: "error".to_string(),
                    message: "Not Found".to_string(),
                },
            )
            .await?;
        }
    }

    Ok(())
}

fn is_loopback_host(host: Option<&str>) -> bool {
    let Some(raw) = host.map(str::trim).filter(|h| !h.is_empty()) else {
        return false;
    };
    let bare = if let Some(rest) = raw.strip_prefix('[') {
        let Some((addr, after)) = rest.split_once(']') else {
            return false;
        };
        if !after.is_empty() && !after.starts_with(':') {
            return false;
        }
        addr
    } else {
        raw.split_once(':').map_or(raw, |(h, _)| h)
    };
    matches!(
        bare.to_ascii_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "::1"
    )
}

fn is_allowed_origin(origin: Option<&str>) -> bool {
    let Some(raw) = origin.map(str::trim) else {
        return true;
    };
    if raw.is_empty() || raw.bytes().any(|b| b < 32 || b == 127) {
        return false;
    }
    let lower = raw.to_ascii_lowercase();
    lower.starts_with("chrome-extension://")
        || lower.starts_with("moz-extension://")
        || lower.starts_with("safari-web-extension://")
        || lower.starts_with("edge-extension://")
}

fn is_blocked_fetch_site(sec_fetch_site: Option<&str>, origin: Option<&str>) -> bool {
    if origin.is_some() {
        return false;
    }
    sec_fetch_site.map(str::trim).is_some_and(|site| {
        matches!(
            site.to_ascii_lowercase().as_str(),
            "cross-site" | "same-site"
        )
    })
}

fn is_json_content_type(content_type: Option<&str>) -> bool {
    content_type
        .and_then(|value| value.split(';').next())
        .map(str::trim)
        .is_some_and(|mime| mime.eq_ignore_ascii_case("application/json"))
}

fn is_valid_http_url(raw: &str) -> bool {
    reqwest::Url::parse(raw).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

fn is_valid_youtube_video_id(id: &str) -> bool {
    id.len() == 11
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn sanitize_referer(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty()
        || trimmed.bytes().any(|byte| byte < 32 || byte == 127)
        || !is_valid_http_url(trimmed)
    {
        return None;
    }
    Some(trimmed.to_owned())
}

fn sanitize_cookies(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() || trimmed.bytes().any(|byte| byte < 32 || byte == 127) {
        return None;
    }
    Some(trimmed.to_owned())
}

fn fallback_filename_from_url(url_str: &str) -> String {
    if let Ok(parsed) = reqwest::Url::parse(url_str)
        && let Some(mut segments) = parsed.path_segments()
        && let Some(last) = segments.rfind(|s| !s.is_empty())
    {
        return sanitize_filename(last);
    }
    "download.bin".to_string()
}

async fn parse_http_request(stream: &mut TcpStream) -> Result<ParsedRequest, ParseError> {
    let mut buffer = [0u8; 4096];
    let mut header_bytes = Vec::new();

    loop {
        let bytes_read = stream
            .read(&mut buffer)
            .await
            .map_err(|_| ParseError::BadRequest)?;
        if bytes_read == 0 {
            return Err(ParseError::BadRequest);
        }

        header_bytes.extend_from_slice(&buffer[..bytes_read]);

        if let Some(pos) = find_header_end(&header_bytes) {
            let header_str = String::from_utf8_lossy(&header_bytes[..pos]);
            let mut lines = header_str.lines();

            let request_line = lines.next().unwrap_or_default();
            let mut parts = request_line.split_whitespace();
            let method = parts.next().unwrap_or("").to_uppercase();
            let path = parts.next().unwrap_or("").to_string();

            let mut content_length = 0usize;
            let mut host = None;
            let mut origin = None;
            let mut sec_fetch_site = None;
            let mut content_type = None;
            for line in lines {
                if let Some((key, val)) = line.split_once(':') {
                    let key_trimmed = key.trim();
                    let val_trimmed = val.trim();
                    if key_trimmed.eq_ignore_ascii_case("content-length") {
                        let len = val_trimmed
                            .parse::<usize>()
                            .map_err(|_| ParseError::BadRequest)?;
                        if len > MAX_BODY_BYTES {
                            return Err(ParseError::PayloadTooLarge);
                        }
                        content_length = len;
                    } else if key_trimmed.eq_ignore_ascii_case("host") {
                        host = Some(val_trimmed.to_string());
                    } else if key_trimmed.eq_ignore_ascii_case("origin") {
                        origin = Some(val_trimmed.to_string());
                    } else if key_trimmed.eq_ignore_ascii_case("sec-fetch-site") {
                        sec_fetch_site = Some(val_trimmed.to_string());
                    } else if key_trimmed.eq_ignore_ascii_case("content-type") {
                        content_type = Some(val_trimmed.to_string());
                    }
                }
            }

            let mut body = header_bytes[pos + 4..].to_vec();
            if body.len() > MAX_BODY_BYTES {
                return Err(ParseError::PayloadTooLarge);
            }

            while body.len() < content_length {
                let remaining = content_length - body.len();
                let to_read = remaining.min(buffer.len());
                let n = stream
                    .read(&mut buffer[..to_read])
                    .await
                    .map_err(|_| ParseError::BadRequest)?;
                if n == 0 {
                    break;
                }
                body.extend_from_slice(&buffer[..n]);
            }

            return Ok(ParsedRequest {
                method,
                path,
                host,
                origin,
                sec_fetch_site,
                content_type,
                body,
            });
        }

        if header_bytes.len() > MAX_HEADER_BYTES {
            return Err(ParseError::BadRequest);
        }
    }
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|w| w == b"\r\n\r\n")
}

fn cors_headers(allowed_origin: Option<&str>) -> String {
    match allowed_origin.filter(|origin| is_allowed_origin(Some(origin))) {
        Some(origin) => format!(
            "Access-Control-Allow-Origin: {origin}\r\n\
Vary: Origin\r\n\
Access-Control-Allow-Methods: GET, POST, OPTIONS\r\n\
Access-Control-Allow-Headers: Content-Type, X-RDM-Client\r\n"
        ),
        None => String::new(),
    }
}

async fn send_cors_preflight(
    stream: &mut TcpStream,
    allowed_origin: Option<&str>,
) -> Result<(), EngineError> {
    let cors = cors_headers(allowed_origin);
    let max_age = if cors.is_empty() {
        ""
    } else {
        "Access-Control-Max-Age: 86400\r\n"
    };
    let headers = format!(
        "HTTP/1.1 204 No Content\r\n{cors}{max_age}Content-Length: 0\r\nConnection: close\r\n\r\n"
    );

    stream.write_all(headers.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

async fn send_json_response<T: serde::Serialize>(
    stream: &mut TcpStream,
    status_code: u16,
    allowed_origin: Option<&str>,
    data: &T,
) -> Result<(), EngineError> {
    let status_text = match status_code {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        500 => "Internal Server Error",
        _ => "Status",
    };

    let body = serde_json::to_vec(data)?;
    let cors = cors_headers(allowed_origin);
    let header = format!(
        "HTTP/1.1 {status_code} {status_text}\r\n\
Content-Type: application/json\r\n\
{cors}\
Content-Length: {}\r\n\
Connection: close\r\n\r\n",
        body.len()
    );

    stream.write_all(header.as_bytes()).await?;
    stream.write_all(&body).await?;
    stream.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_header_end() {
        let raw = b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\nbody";
        assert_eq!(find_header_end(raw), Some(31));

        let invalid = b"GET / HTTP/1.1\r\nHost: localhost\r\n";
        assert_eq!(find_header_end(invalid), None);
    }

    #[test]
    fn test_deserialize_download_request() {
        let json = r#"{"url":"https://example.com/file.zip","filename":"custom.zip","referer":"https://example.com"}"#;
        let req: Result<ExtensionDownloadRequest, _> = serde_json::from_str(json);
        assert!(req.is_ok());
        let req = req.expect("deserialization should succeed");
        assert_eq!(req.url, "https://example.com/file.zip");
        assert_eq!(req.filename, Some("custom.zip".to_string()));
        assert_eq!(req.referer, Some("https://example.com".to_string()));
        assert_eq!(req.cookies, None);

        let json_with_cookies =
            r#"{"url":"https://example.com/file.zip","cookies":"session=abc; theme=dark"}"#;
        let req_with_cookies: ExtensionDownloadRequest =
            serde_json::from_str(json_with_cookies).expect("deserialization with cookies");
        assert_eq!(
            req_with_cookies.cookies.as_deref(),
            Some("session=abc; theme=dark")
        );
    }

    #[test]
    fn test_sanitize_cookies_rejects_empty_and_control_bytes() {
        assert_eq!(sanitize_cookies(None), None);
        assert_eq!(sanitize_cookies(Some("   ")), None);
        assert_eq!(sanitize_cookies(Some("a=b\r\nX-Evil: 1")), None);
        assert_eq!(sanitize_cookies(Some("a=b\x7f")), None);
        assert_eq!(
            sanitize_cookies(Some("  session=abc  ")),
            Some("session=abc".to_string())
        );
    }

    #[tokio::test]
    async fn test_download_endpoint_forwards_cookies_to_probe_and_event() {
        let file_listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock file server");
        let file_addr = file_listener.local_addr().expect("file server addr");
        let file_task = tokio::spawn(async move {
            for _ in 0..2 {
                let Ok((mut sock, _)) = file_listener.accept().await else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let has_cookie = req.contains("cookie: session=abc");
                let response = if has_cookie {
                    "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 1024\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 4096\r\nConnection: close\r\n\r\n"
                };
                let _ = sock.write_all(response.as_bytes()).await;
            }
        });

        let core = Arc::new(Core::new().expect("create core"));
        let mut rx = core.subscribe_intercepted();

        let ipc_listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind ipc listener");
        let ipc_addr = ipc_listener.local_addr().expect("ipc addr");
        let core_srv = Arc::clone(&core);
        let ipc_task = tokio::spawn(async move {
            if let Ok((stream, _)) = ipc_listener.accept().await {
                let _ = handle_connection(stream, core_srv).await;
            }
        });

        let payload = serde_json::json!({
            "url": format!("http://{file_addr}/download/123"),
            "filename": "archive.zip",
            "cookies": "session=abc"
        })
        .to_string();
        let http_req = format!(
            "POST /api/v1/download HTTP/1.1\r\nHost: {ipc_addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        );
        let mut client = TcpStream::connect(ipc_addr).await.expect("connect ipc");
        client
            .write_all(http_req.as_bytes())
            .await
            .expect("write ipc req");
        let mut resp_buf = Vec::new();
        client
            .read_to_end(&mut resp_buf)
            .await
            .expect("read ipc resp");
        let resp_str = String::from_utf8_lossy(&resp_buf);
        assert!(
            resp_str.contains("200 OK"),
            "unexpected response: {resp_str}"
        );

        let intercepted = rx.recv().await.expect("receive intercepted event");
        assert_eq!(intercepted.cookies.as_deref(), Some("session=abc"));
        assert_eq!(intercepted.total_size, 1024);
        assert_eq!(
            intercepted.content_type.as_deref(),
            Some("application/octet-stream")
        );

        ipc_task.abort();
        file_task.abort();
    }

    #[test]
    fn test_fallback_filename_from_url() {
        assert_eq!(
            fallback_filename_from_url("https://example.com/files/archive%20v1.zip?token=123"),
            "archive v1.zip"
        );
        assert_eq!(
            fallback_filename_from_url("https://example.com/"),
            "download.bin"
        );
    }

    async fn send_raw_ipc(request: &str) -> String {
        let core = Arc::new(Core::new().expect("create core"));
        let ipc_listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind ipc listener");
        let ipc_addr = ipc_listener.local_addr().expect("ipc addr");
        let core_srv = Arc::clone(&core);
        let ipc_task = tokio::spawn(async move {
            if let Ok((stream, _)) = ipc_listener.accept().await {
                let _ = handle_connection(stream, core_srv).await;
            }
        });

        let mut client = TcpStream::connect(ipc_addr).await.expect("connect ipc");
        client
            .write_all(request.as_bytes())
            .await
            .expect("write ipc req");
        let mut resp_buf = Vec::new();
        client
            .read_to_end(&mut resp_buf)
            .await
            .expect("read ipc resp");
        ipc_task.abort();
        String::from_utf8_lossy(&resp_buf).into_owned()
    }

    #[tokio::test]
    async fn ipc_security_rejects_bad_host_origin_content_type_and_urls() {
        let bad_host = send_raw_ipc("GET /api/v1/ping HTTP/1.1\r\nHost: evil.com\r\n\r\n").await;
        assert!(bad_host.contains("403 Forbidden"), "{bad_host}");

        let bad_origin_options = send_raw_ipc(
            "OPTIONS /api/v1/download HTTP/1.1\r\nHost: 127.0.0.1:9654\r\nOrigin: https://evil.com\r\n\r\n",
        )
        .await;
        assert!(
            bad_origin_options.contains("403 Forbidden"),
            "{bad_origin_options}"
        );
        assert!(!bad_origin_options.contains("Access-Control-Allow-Origin: *"));

        let bad_origin_post = send_raw_ipc(
            "POST /api/v1/download HTTP/1.1\r\nHost: 127.0.0.1:9654\r\nOrigin: https://evil.com\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}",
        )
        .await;
        assert!(
            bad_origin_post.contains("403 Forbidden"),
            "{bad_origin_post}"
        );

        let ext_origin = send_raw_ipc(
            "OPTIONS /api/v1/download HTTP/1.1\r\nHost: 127.0.0.1:9654\r\nOrigin: chrome-extension://abcdef\r\n\r\n",
        )
        .await;
        assert!(ext_origin.contains("204 No Content"), "{ext_origin}");
        assert!(ext_origin.contains("Access-Control-Allow-Origin: chrome-extension://abcdef"));
        assert!(!ext_origin.contains("Access-Control-Allow-Origin: *"));

        let cross_site = send_raw_ipc(
            "GET /api/v1/ping HTTP/1.1\r\nHost: 127.0.0.1:9654\r\nSec-Fetch-Site: cross-site\r\n\r\n",
        )
        .await;
        assert!(cross_site.contains("403 Forbidden"), "{cross_site}");

        let bad_ctype = send_raw_ipc(
            "POST /api/v1/download HTTP/1.1\r\nHost: 127.0.0.1:9654\r\nContent-Type: text/plain\r\nContent-Length: 2\r\n\r\n{}",
        )
        .await;
        assert!(
            bad_ctype.contains("415 Unsupported Media Type"),
            "{bad_ctype}"
        );

        let bad_url_payload = r#"{"url":"file:///etc/passwd"}"#;
        let bad_url = send_raw_ipc(&format!(
            "POST /api/v1/download HTTP/1.1\r\nHost: 127.0.0.1:9654\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{bad_url_payload}",
            bad_url_payload.len()
        ))
        .await;
        assert!(bad_url.contains("400 Bad Request"), "{bad_url}");

        let bad_yt = send_raw_ipc(
            "GET /api/v1/youtube?v=--exec=evil HTTP/1.1\r\nHost: 127.0.0.1:9654\r\n\r\n",
        )
        .await;
        assert!(bad_yt.contains("400 Bad Request"), "{bad_yt}");
    }
}
