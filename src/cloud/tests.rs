//! Provider adapters against a loopback HTTP server: exact URL, auth header,
//! request fields, and response parsing without touching any real provider.
//!
//! Each test owns its server and, for the two runtime tests, a mutex so the
//! process-wide active provider is never shared between threads. Under
//! `cargo nextest` every test is its own process anyway.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Mutex, MutexGuard};
use std::thread;
use std::time::Duration;

use super::catalog::{ProviderId, ProviderSettings};
use super::providers::{ProviderRequest, transcribe};
use super::result::CloudResult;
use super::{CloudResult as Reexported, active, active_label, apply};

const KEY: &str = "sk-secret-test-key";

struct Captured {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

impl Captured {
    fn header(&self, name: &str) -> &str {
        self.headers
            .get(&name.to_ascii_lowercase())
            .map(String::as_str)
            .unwrap_or("")
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// Serves `responses` in order, one request each, capturing every request.
fn serve(responses: &[(u16, &'static str)]) -> (String, thread::JoinHandle<Vec<Captured>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let responses: Vec<(u16, &'static str)> = responses.to_vec();
    let handle = thread::spawn(move || {
        responses
            .into_iter()
            .map(|(status, response)| {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                let mut parts = request_line.split_whitespace();
                let method = parts.next().unwrap_or("").to_owned();
                let path = parts.next().unwrap_or("").to_owned();
                let mut headers = HashMap::new();
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':') {
                        headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
                    }
                }
                let length: usize = headers
                    .get("content-length")
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0);
                let mut body = vec![0_u8; length];
                reader.read_exact(&mut body).unwrap();
                let reason = match status {
                    200 => "OK",
                    201 => "Created",
                    400 => "Bad Request",
                    401 => "Unauthorized",
                    429 => "Too Many Requests",
                    500 => "Internal Server Error",
                    _ => "Status",
                };
                write!(
                    stream,
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
                    response.len()
                )
                .unwrap();
                Captured {
                    method,
                    path,
                    headers,
                    body,
                }
            })
            .collect()
    });
    (base, handle)
}

fn samples() -> Vec<f32> {
    (0..3200)
        .map(|index| ((index as f32) * 0.01).sin() * 0.2)
        .collect()
}

fn request<'a>(
    provider: ProviderId,
    model: &'a str,
    base_url: &'a str,
    language: Option<&'a str>,
    terms: &'a [String],
    samples: &'a [f32],
) -> ProviderRequest<'a> {
    ProviderRequest {
        provider,
        model,
        api_key: Some(KEY),
        base_url,
        language,
        terms,
        samples,
    }
}

#[test]
fn openai_gpt_transcribe_sends_languages_and_keywords_and_reads_languages() {
    let (base, server) = serve(&[(
        200,
        r#"{"text":"Bonjour le monde","languages":[{"code":"fr"}]}"#,
    )]);
    let terms = vec!["Hexternal".to_owned(), "OpenAI".to_owned()];
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::OpenAi,
        "gpt-transcribe",
        &format!("{base}/v1"),
        Some("fr"),
        &terms,
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "Bonjour le monde");
    assert_eq!(result.language.as_deref(), Some("fr"));
    let captured = server.join().unwrap().remove(0);
    assert_eq!(captured.method, "POST");
    assert_eq!(captured.path, "/v1/audio/transcriptions");
    assert_eq!(captured.header("authorization"), format!("Bearer {KEY}"));
    assert!(
        captured
            .header("content-type")
            .starts_with("multipart/form-data; boundary=")
    );
    let body = captured.text();
    assert!(body.contains(
        "name=\"model\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\ngpt-transcribe\r\n"
    ));
    assert!(
        body.contains(
            "name=\"languages[]\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nfr\r\n"
        )
    );
    assert!(body.contains(
        "name=\"keywords[]\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHexternal\r\n"
    ));
    assert!(body.contains("filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\nRIFF"));
    assert!(!body.contains("name=\"language\""));
}

#[test]
fn openai_legacy_model_uses_language_and_prompt() {
    let (base, server) = serve(&[(200, r#"{"text":"Hello"}"#)]);
    let terms = vec!["Hexternal".to_owned()];
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::OpenAi,
        "whisper-1",
        &format!("{base}/v1"),
        Some("en"),
        &terms,
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "Hello");
    assert_eq!(result.language.as_deref(), Some("en"));
    let body = server.join().unwrap().remove(0).text();
    assert!(
        body.contains("name=\"language\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nen\r\n")
    );
    assert!(body.contains("Names and terms that may appear in the speech: Hexternal"));
    assert!(!body.contains("name=\"languages[]\""));
}

#[test]
fn openai_reports_a_refused_key_without_leaking_it() {
    let (base, server) = serve(&[(
        401,
        r#"{"error":{"message":"Incorrect API key provided: sk-secret-test-key","type":"invalid_request_error"}}"#,
    )]);
    let clip = samples();
    let error = transcribe(&request(
        ProviderId::OpenAi,
        "gpt-transcribe",
        &format!("{base}/v1"),
        Some("en"),
        &[],
        &clip,
    ))
    .unwrap_err();
    assert!(error.contains("OpenAI returned HTTP 401"), "{error}");
    assert!(error.contains("Check the API key"), "{error}");
    assert!(!error.contains(KEY), "the key leaked: {error}");
    assert!(error.contains("[redacted]"));
    server.join().unwrap();
}

#[test]
fn gemini_transcribe_sends_inline_audio_and_reads_audio_transcription() {
    let (base, server) = serve(&[(
        200,
        r#"{"candidates":[{"content":{"parts":[{"text":"Bonjour","audioTranscription":{"text":"Bonjour","languageCode":"fr","words":[{"word":"Bonjour","startOffset":"0.100s","endOffset":"0.500s"}]}}]},"finishReason":"STOP"}]}"#,
    )]);
    let terms = vec!["Hexternal".to_owned()];
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::Gemini,
        "gemini-transcribe-1",
        &base,
        Some("fr"),
        &terms,
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "Bonjour");
    assert_eq!(result.language.as_deref(), Some("fr"));
    assert_eq!(result.words.len(), 1);
    assert_eq!(result.words[0].start_ms, 100);
    assert_eq!(result.words[0].end_ms, 500);
    let captured = server.join().unwrap().remove(0);
    assert_eq!(
        captured.path,
        "/v1beta/models/gemini-transcribe-1:generateContent"
    );
    assert_eq!(captured.header("x-goog-api-key"), KEY);
    assert!(captured.header("authorization").is_empty());
    let body: serde_json::Value = serde_json::from_slice(&captured.body).unwrap();
    let audio = &body["contents"][0]["parts"][0]["inlineData"];
    assert_eq!(audio["mimeType"], "audio/wav");
    let base64 = audio["data"].as_str().unwrap();
    assert!(base64.starts_with("UklGR"), "WAV base64 starts with RIFF");
    assert_eq!(
        body["generationConfig"]["audioTranscriptionConfig"]["mode"],
        "VERBATIM"
    );
    assert_eq!(
        body["generationConfig"]["audioTranscriptionConfig"]["wordTimestamp"],
        true
    );
    assert_eq!(
        body["generationConfig"]["audioTranscriptionConfig"]["languageCodes"][0],
        "fr"
    );
    assert_eq!(
        body["generationConfig"]["audioTranscriptionConfig"]["customVocabulary"][0],
        "Hexternal"
    );
}

#[test]
fn gemini_general_model_transcribes_through_a_prompt() {
    let (base, server) = serve(&[(
        200,
        r#"{"candidates":[{"content":{"parts":[{"text":"Hello there"}]}}]}"#,
    )]);
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::Gemini,
        "gemini-helium",
        &base,
        None,
        &[],
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "Hello there");
    let captured = server.join().unwrap().remove(0);
    assert_eq!(
        captured.path,
        "/v1beta/models/gemini-helium:generateContent"
    );
    let body: serde_json::Value = serde_json::from_slice(&captured.body).unwrap();
    assert!(
        body["contents"][0]["parts"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Transcribe the speech")
    );
    assert!(body["contents"][0]["parts"][1]["inlineData"]["data"].is_string());
    assert!(body.get("generationConfig").is_none());
}

#[test]
fn xai_puts_fields_before_the_file_and_reads_word_seconds() {
    let (base, server) = serve(&[(
        200,
        r#"{"text":"Bonjour","language":"fr","duration":1.2,"words":[{"text":"Bonjour","start":0.1,"end":0.6}]}"#,
    )]);
    let terms = vec!["Hexternal".to_owned()];
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::Xai,
        "grok-voice-transcribe-2.0",
        &base,
        Some("fr"),
        &terms,
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "Bonjour");
    assert_eq!(result.language.as_deref(), Some("fr"));
    assert_eq!(result.words[0].start_ms, 100);
    assert_eq!(result.words[0].end_ms, 600);
    let captured = server.join().unwrap().remove(0);
    assert_eq!(captured.path, "/v1/stt");
    assert_eq!(captured.header("authorization"), format!("Bearer {KEY}"));
    let body = captured.text();
    let model = body.find("name=\"model\"").unwrap();
    let format = body.find("name=\"format\"").unwrap();
    let keyterm = body.find("name=\"keyterm\"").unwrap();
    let file = body.find("name=\"file\"").unwrap();
    assert!(
        model < format && format < keyterm && keyterm < file,
        "file must be last"
    );
}

#[test]
fn deepgram_uses_token_auth_query_options_and_reads_nested_results() {
    let (base, server) = serve(&[(
        200,
        r#"{"metadata":{"duration":1.2},"results":{"channels":[{"detected_language":"fr","alternatives":[{"transcript":"Bonjour le monde.","words":[{"word":"Bonjour","punctuated_word":"Bonjour","start":0.1,"end":0.4},{"word":"le","punctuated_word":"le","start":0.4,"end":0.5},{"word":"monde","punctuated_word":"monde.","start":0.5,"end":0.9}]}]}],"utterances":[{"start":0.1,"end":0.9,"transcript":"Bonjour le monde."}]}}"#,
    )]);
    let terms = vec!["Hexternal".to_owned()];
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::Deepgram,
        "nova-3",
        &format!("{base}/v1"),
        Some("fr"),
        &terms,
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "Bonjour le monde.");
    assert_eq!(result.language.as_deref(), Some("fr"));
    assert_eq!(result.words.len(), 3);
    assert_eq!(result.words[2].text, "monde.");
    assert_eq!(result.words[2].end_ms, 900);
    assert_eq!(result.segments.len(), 1);
    assert_eq!(result.segments[0].text, "Bonjour le monde.");
    let captured = server.join().unwrap().remove(0);
    assert!(captured.path.starts_with("/v1/listen?"));
    assert!(captured.path.contains("model=nova-3"));
    assert!(captured.path.contains("smart_format=true"));
    assert!(captured.path.contains("utterances=true"));
    assert!(captured.path.contains("language=fr"));
    assert!(captured.path.contains("keyterm=Hexternal"));
    assert!(!captured.path.contains("detect_language"));
    assert_eq!(captured.header("authorization"), format!("Token {KEY}"));
    assert_eq!(captured.header("content-type"), "audio/wav");
    assert!(captured.body.starts_with(b"RIFF"));
}

#[test]
fn deepgram_auto_detects_and_maps_special_languages() {
    let (base, server) = serve(&[(
        200,
        r#"{"results":{"channels":[{"detected_language":"yue","alternatives":[{"transcript":"你好","words":[]}]}]}}"#,
    )]);
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::Deepgram,
        "nova-3",
        &format!("{base}/v1"),
        None,
        &[],
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "你好");
    assert_eq!(result.language.as_deref(), Some("yue"));
    let captured = server.join().unwrap().remove(0);
    assert!(captured.path.contains("detect_language=true"));
    assert!(!captured.path.contains("keyterm="));

    // An explicit Cantonese hint is sent as Deepgram's zh-HK.
    let (base, server) = serve(&[(
        200,
        r#"{"results":{"channels":[{"alternatives":[{"transcript":"你好","words":[]}]}]}}"#,
    )]);
    transcribe(&request(
        ProviderId::Deepgram,
        "nova-3",
        &format!("{base}/v1"),
        Some("yue"),
        &[],
        &clip,
    ))
    .unwrap();
    let captured = server.join().unwrap().remove(0);
    assert!(
        captured.path.contains("language=zh-HK"),
        "{}",
        captured.path
    );
}

#[test]
fn assemblyai_sync_sends_config_before_audio_and_reads_millisecond_words() {
    let (base, server) = serve(&[(
        200,
        r#"{"text":"Bonjour","words":[{"text":"Bonjour","confidence":0.9,"start":100,"end":600}],"confidence":0.9,"audio_duration_ms":1200}"#,
    )]);
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::AssemblyAi,
        "universal-3-6-pro",
        &format!("{base}/v1"),
        Some("fr"),
        &[],
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "Bonjour");
    assert_eq!(result.language.as_deref(), Some("fr"));
    assert_eq!(result.words[0].start_ms, 100);
    assert_eq!(result.words[0].end_ms, 600);
    let captured = server.join().unwrap().remove(0);
    assert_eq!(captured.path, "/v1/transcribe");
    assert_eq!(captured.header("authorization"), KEY);
    assert_eq!(captured.header("x-aai-model"), "universal-3-6-pro");
    let body = captured.text();
    let config = body.find("name=\"config\"").unwrap();
    let audio = body.find("name=\"audio\"").unwrap();
    assert!(config < audio);
    // serde_json's map orders keys alphabetically.
    assert!(
        body.contains(
            "Content-Type: application/json\r\n\r\n{\"language_codes\":[\"fr\"],\"timestamps\":true}"
        ),
        "{body}"
    );
    assert!(body.contains("filename=\"audio.wav\"\r\nContent-Type: audio/wav"));
}

#[test]
fn elevenlabs_uses_xi_api_key_and_filters_spacing_words() {
    let (base, server) = serve(&[(
        200,
        r#"{"text":"Bonjour le monde","language_code":"fra","words":[{"text":"Bonjour","type":"word","start":0.1,"end":0.4},{"text":" ","type":"spacing"},{"text":"le","type":"word","start":0.4,"end":0.5},{"text":"monde","type":"word","start":0.5,"end":0.9}]}"#,
    )]);
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::ElevenLabs,
        "scribe_v3",
        &base,
        Some("fr"),
        &[],
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "Bonjour le monde");
    assert_eq!(result.language.as_deref(), Some("fra"));
    assert_eq!(result.words.len(), 3);
    assert_eq!(result.words[2].end_ms, 900);
    let captured = server.join().unwrap().remove(0);
    assert_eq!(captured.path, "/v1/speech-to-text");
    assert_eq!(captured.header("xi-api-key"), KEY);
    let body = captured.text();
    assert!(body.contains("scribe_v3"));
    assert!(body.contains("timestamps_granularity"));
    assert!(body.contains("language_code"));
}

#[test]
fn mistral_sends_two_letter_language_and_context_bias() {
    let (base, server) = serve(&[(
        200,
        r#"{"model":"voxtral-mini-transcribe-3","text":"Bonjour","language":null,"segments":[]}"#,
    )]);
    let terms = vec!["Hexternal".to_owned()];
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::Mistral,
        "voxtral-mini-transcribe-3",
        &format!("{base}/v1"),
        Some("fr"),
        &terms,
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "Bonjour");
    assert_eq!(result.language.as_deref(), Some("fr"));
    let body = server.join().unwrap().remove(0).text();
    assert!(
        body.contains("name=\"language\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nfr\r\n")
    );
    assert!(body.contains(
        "name=\"context_bias\"\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHexternal\r\n"
    ));
    assert!(!body.contains("name=\"prompt\""));
}

#[test]
fn openrouter_sends_native_json_with_base64_audio() {
    let (base, server) = serve(&[(200, r#"{"text":"Hello world","usage":{"seconds":1.2}}"#)]);
    let terms = vec!["Hexternal".to_owned()];
    let clip = samples();
    let result = transcribe(&request(
        ProviderId::OpenRouter,
        "openai/gpt-transcribe",
        &format!("{base}/api/v1"),
        Some("en"),
        &terms,
        &clip,
    ))
    .unwrap();
    assert_eq!(result.text, "Hello world");
    let captured = server.join().unwrap().remove(0);
    assert_eq!(captured.path, "/api/v1/audio/transcriptions");
    assert_eq!(captured.header("authorization"), format!("Bearer {KEY}"));
    assert_eq!(captured.header("content-type"), "application/json");
    let body: serde_json::Value = serde_json::from_slice(&captured.body).unwrap();
    assert_eq!(body["model"], "openai/gpt-transcribe");
    assert_eq!(body["language"], "en");
    assert_eq!(body["input_audio"]["format"], "wav");
    assert!(
        body["input_audio"]["data"]
            .as_str()
            .unwrap()
            .starts_with("UklGR")
    );
    assert!(body["prompt"].as_str().unwrap().contains("Hexternal"));
}

#[test]
fn custom_provider_needs_no_key_and_sends_no_authorization_header() {
    let (base, server) = serve(&[(200, r#"{"text":"Local whisper"}"#)]);
    let clip = samples();
    let result = transcribe(&ProviderRequest {
        provider: ProviderId::Custom,
        model: "whisper-1",
        api_key: None,
        base_url: &format!("{base}/v1"),
        language: Some("auto"),
        terms: &[],
        samples: &clip,
    })
    .unwrap();
    assert_eq!(result.text, "Local whisper");
    let captured = server.join().unwrap().remove(0);
    assert_eq!(captured.path, "/v1/audio/transcriptions");
    assert!(captured.header("authorization").is_empty());
    assert!(!captured.text().contains("name=\"language\""));
}

#[test]
fn official_providers_require_a_key() {
    let clip = samples();
    let error = transcribe(&ProviderRequest {
        provider: ProviderId::OpenAi,
        model: "gpt-transcribe",
        api_key: None,
        base_url: "http://127.0.0.1:1/v1",
        language: None,
        terms: &[],
        samples: &clip,
    })
    .unwrap_err();
    assert!(error.contains("OpenAI needs an API key"), "{error}");
}

#[test]
fn a_provider_answer_that_is_not_json_names_the_provider() {
    let (base, server) = serve(&[(200, "not json at all")]);
    let clip = samples();
    let error = transcribe(&request(
        ProviderId::Groq,
        "whisper-large-v3-turbo",
        &format!("{base}/openai/v1"),
        None,
        &[],
        &clip,
    ))
    .unwrap_err();
    assert!(error.contains("Groq sent an answer"), "{error}");
    server.join().unwrap();
}

/// Serializes the tests that touch the process-wide active provider.
static RUNTIME: Mutex<()> = Mutex::new(());

fn runtime_lock() -> MutexGuard<'static, ()> {
    RUNTIME.lock().unwrap_or_else(|error| error.into_inner())
}

#[test]
fn the_runtime_routes_a_clip_to_the_custom_provider_and_labels_it() {
    let _guard = runtime_lock();
    let (base, server) = serve(&[(200, r#"{"text":"Via runtime"}"#)]);
    let settings = ProviderSettings {
        active: Some(ProviderId::Custom),
        custom_base_url: Some(format!("{base}/v1")),
        custom_model: Some("test-model".into()),
        ..Default::default()
    };
    apply(&settings);
    assert!(active());
    assert_eq!(
        active_label().as_deref(),
        Some("Custom (OpenAI-compatible) · test-model")
    );
    let result = super::transcribe(&samples(), "en").unwrap();
    assert_eq!(result.text, "Via runtime");
    let captured = server.join().unwrap().remove(0);
    let body = captured.text();
    assert!(body.contains("test-model"));
    apply(&ProviderSettings::default());
    assert!(!active());
    assert!(active_label().is_none());
    assert_eq!(
        super::transcribe(&samples(), "en").unwrap_err(),
        "No cloud transcription provider is selected."
    );
}

#[test]
fn a_missing_key_is_a_clear_error_and_not_a_local_fallback() {
    let _guard = runtime_lock();
    apply(&ProviderSettings {
        active: Some(ProviderId::OpenAi),
        ..Default::default()
    });
    assert!(active(), "the provider is selected even without a key");
    let error = super::transcribe(&samples(), "en").unwrap_err();
    assert!(error.contains("OpenAI needs an API key"), "{error}");
    assert!(
        error.contains("Settings › General › Cloud transcription"),
        "{error}"
    );
    apply(&ProviderSettings::default());
}

/// The dictation engine takes the provider branch ahead of its worker: the
/// clip reaches the provider and the local model is never touched, even when
/// the engine has none.
#[cfg(not(target_os = "macos"))]
#[test]
fn the_engine_finishes_a_dictation_through_the_provider_without_a_local_model() {
    let _guard = runtime_lock();
    let (base, server) = serve(&[(200, r#"{"text":"From the engine"}"#)]);
    apply(&ProviderSettings {
        active: Some(ProviderId::Custom),
        custom_base_url: Some(format!("{base}/v1")),
        custom_model: Some("test-model".into()),
        ..Default::default()
    });
    let (engine, _commands) =
        crate::transcription::engine::TranscriptionEngine::for_test_without_streaming();
    assert!(!engine.streams());
    assert_eq!(engine.held_selection(), None);
    assert!(engine.begin_pause_chunks().is_none());
    let pending = engine.finish(None, None, samples()).unwrap();
    let transcribed = pending.wait().unwrap();
    assert_eq!(transcribed.text, "From the engine");
    assert_eq!(
        transcribed.source,
        crate::transcription::engine::Source::Offline
    );
    server.join().unwrap();
    apply(&ProviderSettings::default());
}

/// A provider's native word timings answer a word request; a segment request
/// is refused unless the provider returned segments, rather than estimated.
#[test]
fn timing_levels_are_answered_only_from_native_timings() {
    use crate::transcription::transcript::TimestampLevel;
    let words_only = CloudResult {
        text: "hi".into(),
        words: vec![crate::transcription::transcript::TranscriptSegment {
            start_ms: 0,
            end_ms: 100,
            text: "hi".into(),
        }],
        ..Default::default()
    };
    assert!(words_only.has_timings_for(TimestampLevel::None));
    assert!(words_only.has_timings_for(TimestampLevel::Word));
    assert!(!words_only.has_timings_for(TimestampLevel::Segment));
    let empty = Reexported::default();
    assert!(empty.has_timings_for(TimestampLevel::None));
    assert!(!empty.has_timings_for(TimestampLevel::Word));
}
