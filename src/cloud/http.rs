//! Small HTTP and multipart helpers shared by the provider adapters.
//!
//! Every request goes through [`crate::net::agent`], so proxies, platform TLS,
//! and the OS's trusted roots work exactly as they do for model downloads.
//! Keys travel in headers, never in URLs, so a URL that reaches a log or an
//! error message carries no secret. Error bodies are parsed defensively and
//! truncated; the key is redacted from anything a person sees.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde_json::Value;

/// The largest response body Hexternal reads from a provider. Transcripts for
/// a short clip are tiny; a generous cap keeps a misbehaving endpoint from
/// exhausting memory.
const MAX_RESPONSE_BYTES: u64 = 4 * 1024 * 1024;
/// How long one provider call may take, upload included. `hex transcribe`
/// sends 30 s pieces, so even a slow upload and a synchronous AssemblyAI or
/// xAI run finish well inside this.
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// The raw answer from a provider: HTTP status and decoded body. Non-2xx
/// statuses are returned as values, not errors, so the adapter can show the
/// provider's own explanation.
pub(crate) struct Response {
    pub status: u16,
    pub body: String,
}

impl Response {
    pub(crate) fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// One part of a multipart/form-data body, in order.
pub(crate) enum Part<'a> {
    Text {
        name: &'a str,
        value: &'a str,
    },
    /// A string part with `Content-Type: application/json`, such as
    /// AssemblyAI Sync's `config`.
    Json {
        name: &'a str,
        value: &'a str,
    },
    File {
        name: &'a str,
        filename: &'a str,
        content_type: &'a str,
        bytes: &'a [u8],
    },
}

/// Builds a multipart/form-data body and its Content-Type. The boundary is
/// unique per call and checked against nothing in the payload: the chance of
/// it colliding with audio bytes is negligible, and providers only parse on
/// it at line starts.
pub(crate) fn multipart<'a>(parts: &[Part<'a>]) -> (String, Vec<u8>) {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_nanos());
    let boundary = format!(
        "----HexternalBoundary{:x}{:x}{:x}",
        std::process::id(),
        sequence,
        nanos
    );
    let mut body = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match part {
            Part::Text { name, value } => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(value.as_bytes());
            }
            Part::Json { name, value } => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"\r\nContent-Type: application/json\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(value.as_bytes());
            }
            Part::File {
                name,
                filename,
                content_type,
                bytes,
            } => {
                body.extend_from_slice(
                    format!(
                        "Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
                    )
                    .as_bytes(),
                );
                body.extend_from_slice(bytes);
            }
        }
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

/// `base` with `path` appended, without a double slash. `base` is usually a
/// versioned root (`https://api.openai.com/v1`) and `path` starts with `/`.
pub(crate) fn join_url(base: &str, path: &str) -> String {
    format!(
        "{}/{}",
        base.trim_end_matches('/'),
        path.trim_start_matches('/')
    )
}

/// Sends one request and returns its status and body. Transport failures are
/// already in a person's words, with no URL path or key.
pub(crate) fn send(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    content_type: Option<&str>,
    body: &[u8],
    timeout: Duration,
) -> Result<Response, String> {
    let agent = crate::net::agent(url, |config| {
        config
            .http_status_as_error(false)
            .timeout_global(Some(timeout))
    });
    if method != "POST" {
        return Err(format!("unsupported HTTP method {method}"));
    }
    let mut request = agent.post(url);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    if let Some(content_type) = content_type {
        request = request.content_type(content_type);
    }
    let mut response = match request.send(body) {
        Ok(response) => response,
        Err(error) => return Err(crate::net::unreachable(url, &error)),
    };
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_string()
        .map_err(|error| match error {
            ureq::Error::Timeout(_) => "The provider's answer timed out.".to_owned(),
            ureq::Error::Io(error) => format!("The provider's answer could not be read ({error})."),
            other => format!("The provider's answer could not be read ({other})."),
        })?;
    Ok(Response { status, body })
}

/// The most specific human message in a provider's error body.
///
/// Providers disagree on the envelope: OpenAI/Gemini/xAI use
/// `{"error":{"message":…}}`, Deepgram uses `err_msg`, AssemblyAI Sync uses
/// RFC 9457 `title`/`detail`, ElevenLabs uses `detail:[{msg}]`, and others
/// put a plain string in `error` or `message`. Anything that is not JSON
/// falls back to a short plain-text snippet.
pub(crate) fn error_message(body: &str) -> Option<String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        let candidates = [
            "/error/message",
            "/error",
            "/message",
            "/err_msg",
            "/error_message",
            "/detail",
            "/detail/0/msg",
            "/detail/0/message",
            "/title",
            "/error/title",
            "/failure",
            "/failure_detail",
        ];
        for pointer in candidates {
            let Some(value) = value.pointer(pointer) else {
                continue;
            };
            let text = match value {
                Value::String(text) => text.trim().to_owned(),
                Value::Object(object) => object
                    .get("message")
                    .or_else(|| object.get("title"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("")
                    .to_owned(),
                _ => String::new(),
            };
            if !text.is_empty() {
                return Some(clip(&text));
            }
        }
        // RFC 9457: a title alone is vague; `detail` above is better. If
        // only a status member is there, say nothing rather than print JSON.
        return None;
    }
    // A plain-text error (some gateways): keep one short line.
    let first = trimmed
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    if first.is_empty() || first.starts_with('<') || first.starts_with('{') {
        return None;
    }
    Some(clip(first))
}

/// The message a person sees for a non-2xx provider answer.
pub(crate) fn provider_error(
    provider: &str,
    status: u16,
    body: &str,
    api_key: Option<&str>,
) -> String {
    let detail = error_message(body).map(|message| redact(&message, api_key));
    let hint = match status {
        401 | 403 => Some("Check the API key in Settings › General › Cloud transcription"),
        402 => Some("The provider account has no credit left"),
        413 => Some("The clip is too large for this provider"),
        429 => Some("The provider is rate-limiting requests; try again shortly"),
        500..=599 => Some("The provider had a server error; try again shortly"),
        _ => None,
    };
    match (detail, hint) {
        (Some(detail), Some(hint)) => {
            format!("{provider} returned HTTP {status}: {detail}. {hint}.")
        }
        (Some(detail), None) => format!("{provider} returned HTTP {status}: {detail}."),
        (None, Some(hint)) => format!("{provider} returned HTTP {status}. {hint}."),
        (None, None) => format!("{provider} returned HTTP {status}."),
    }
}

/// Removes a key from any text that may be shown or logged.
pub(crate) fn redact(text: &str, secret: Option<&str>) -> String {
    match secret.map(str::trim).filter(|secret| !secret.is_empty()) {
        Some(secret) => text.replace(secret, "[redacted]"),
        None => text.to_owned(),
    }
}

/// Keeps an error snippet short and on one line.
fn clip(text: &str) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    const MAX_CHARS: usize = 280;
    if collapsed.chars().count() <= MAX_CHARS {
        return collapsed;
    }
    let mut clipped: String = collapsed.chars().take(MAX_CHARS).collect();
    clipped.push('…');
    clipped
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipart_has_every_part_in_order_and_a_boundary() {
        let (content_type, body) = multipart(&[
            Part::Text {
                name: "model",
                value: "gpt-transcribe",
            },
            Part::Json {
                name: "config",
                value: r#"{"timestamps":true}"#,
            },
            Part::File {
                name: "file",
                filename: "audio.wav",
                content_type: "audio/wav",
                bytes: b"RIFFdata",
            },
        ]);
        let boundary = content_type
            .strip_prefix("multipart/form-data; boundary=")
            .expect("multipart content type");
        assert!(!boundary.is_empty());
        let text = String::from_utf8(body).unwrap();
        assert!(text.starts_with(&format!("--{boundary}\r\n")));
        assert!(text.ends_with(&format!("--{boundary}--\r\n")));
        let model = text.find("name=\"model\"").unwrap();
        let config = text.find("name=\"config\"").unwrap();
        let file = text.find("name=\"file\"").unwrap();
        assert!(model < config && config < file);
        assert!(text.contains("Content-Type: text/plain; charset=utf-8\r\n\r\ngpt-transcribe\r\n"));
        assert!(text.contains("Content-Type: application/json\r\n\r\n{\"timestamps\":true}\r\n"));
        assert!(
            text.contains(
                "Content-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\nRIFFdata\r\n"
            )
        );
    }

    #[test]
    fn join_url_does_not_double_slashes() {
        assert_eq!(
            join_url("https://api.openai.com/v1/", "/audio/transcriptions"),
            "https://api.openai.com/v1/audio/transcriptions"
        );
        assert_eq!(
            join_url("https://api.grok.com", "/v1/stt"),
            "https://api.grok.com/v1/stt"
        );
    }

    #[test]
    fn error_messages_are_found_across_provider_envelopes() {
        let openai = r#"{"error":{"message":"Incorrect API key provided: sk-test","type":"invalid_request_error"}}"#;
        assert!(error_message(openai).unwrap().contains("Incorrect API key"));
        let deepgram =
            r#"{"err_code":"INVALID_AUTH","err_msg":"Invalid credentials.","request_id":"x"}"#;
        assert_eq!(
            error_message(deepgram).as_deref(),
            Some("Invalid credentials.")
        );
        let assembly = r#"{"status":400,"title":"Bad Audio","detail":"Audio must be 16-bit WAV."}"#;
        assert_eq!(
            error_message(assembly).as_deref(),
            Some("Audio must be 16-bit WAV.")
        );
        let eleven =
            r#"{"detail":[{"loc":["body","file"],"msg":"File too short","type":"value_error"}]}"#;
        assert_eq!(error_message(eleven).as_deref(), Some("File too short"));
        let gemini =
            r#"{"error":{"code":401,"message":"API key not valid.","status":"UNAUTHENTICATED"}}"#;
        assert_eq!(error_message(gemini).as_deref(), Some("API key not valid."));
        let plain = "upstream connect error\nsecond line";
        assert_eq!(
            error_message(plain).as_deref(),
            Some("upstream connect error")
        );
        assert_eq!(error_message(""), None);
        assert_eq!(error_message("<html>bad gateway</html>"), None);
        assert_eq!(error_message(r#"{"status":"failed"}"#), None);
    }

    #[test]
    fn a_provider_error_redacts_the_key_and_adds_a_hint() {
        let message = provider_error(
            "OpenAI",
            401,
            r#"{"error":{"message":"Incorrect API key provided: sk-secret"}}"#,
            Some("sk-secret"),
        );
        assert!(message.contains("OpenAI returned HTTP 401"));
        assert!(message.contains("Incorrect API key provided: [redacted]"));
        assert!(message.contains("Check the API key"));
        assert!(!message.contains("sk-secret"));

        let message = provider_error("Deepgram", 429, "", Some("dg-secret"));
        assert!(message.contains("HTTP 429"));
        assert!(message.contains("rate-limiting"));
    }

    #[test]
    fn long_error_details_are_clipped() {
        let huge = "x".repeat(1000);
        let message = error_message(&format!(r#"{{"error":{{"message":"{huge}"}}}}"#)).unwrap();
        assert!(message.ends_with('…'));
        assert!(message.chars().count() <= 281);
    }
}
