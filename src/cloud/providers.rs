//! The provider adapters: one function per wire shape, sharing the WAV
//! encoder, the multipart builder, and the normalized result.
//!
//! Each adapter sends the smallest request the provider needs for a short
//! dictation clip, explicitly names a model, and maps the provider's answer
//! into [`CloudResult`]. Timings are optional: an adapter returns only what
//! the provider natively reports (never estimates), and the service refuses
//! a timing level the provider couldn't answer.

use serde::Deserialize;

use super::audio::wav_16k_mono;
use super::catalog::{ProviderId, Wire};
use super::http::{self, Part};
use super::result::{CloudResult, ms_to_ms, seconds_to_ms};
use crate::transcription::models::AUTO_LANGUAGE;
use crate::transcription::transcript::TranscriptSegment;

/// One request to a provider, assembled by [`super::transcribe`] or a test.
pub(crate) struct ProviderRequest<'a> {
    pub provider: ProviderId,
    pub model: &'a str,
    /// `None` only for the Custom provider (a local OpenAI-compatible server
    /// that needs no key).
    pub api_key: Option<&'a str>,
    /// The provider's base URL, without a trailing slash.
    pub base_url: &'a str,
    /// Hex's saved language code (`en`, `auto`, …).
    pub language: Option<&'a str>,
    /// Vocabulary terms the provider can be hinted with.
    pub terms: &'a [String],
    /// Normalized 16 kHz mono f32 audio.
    pub samples: &'a [f32],
}

/// Sends one request through the adapter for `request.provider`.
pub(crate) fn transcribe(request: &ProviderRequest<'_>) -> Result<CloudResult, String> {
    if request.samples.is_empty() {
        return Err("The recording is empty.".into());
    }
    let provider = request.provider;
    let info = provider.info();
    if provider != ProviderId::Custom && request.api_key.is_none_or(|key| key.trim().is_empty()) {
        return Err(format!(
            "{} needs an API key. Add one in Settings › General › Cloud transcription.",
            info.name
        ));
    }
    if request.model.trim().is_empty() {
        return Err(format!("{} needs a model id.", info.name));
    }
    let wav = wav_16k_mono(request.samples);
    match info.wire {
        Wire::OpenAi => openai(request, &wav),
        Wire::OpenAiCompatible => openai_compatible(request, &wav),
        Wire::Xai => xai(request, &wav),
        Wire::Gemini => super::gemini::transcribe(request, &wav),
        Wire::Deepgram => deepgram(request, &wav),
        Wire::AssemblyAiSync => assemblyai_sync(request, &wav),
        Wire::ElevenLabs => elevenlabs(request, &wav),
        Wire::OpenRouter => openrouter(request, &wav),
    }
}

/// Hex's `auto` means "let the provider detect it"; providers accept the
/// hint only when a real language is chosen.
fn language_hint(language: Option<&str>) -> Option<&str> {
    language
        .map(str::trim)
        .filter(|language| !language.is_empty() && !language.eq_ignore_ascii_case(AUTO_LANGUAGE))
}

fn require_ok(
    provider: &str,
    response: http::Response,
    api_key: Option<&str>,
) -> Result<http::Response, String> {
    if response.ok() {
        return Ok(response);
    }
    Err(http::provider_error(
        provider,
        response.status,
        &response.body,
        api_key,
    ))
}

fn parse<T: serde::de::DeserializeOwned>(
    provider: &str,
    response: &http::Response,
    api_key: Option<&str>,
) -> Result<T, String> {
    serde_json::from_str::<T>(&response.body).map_err(|_| {
        let snippet = http::error_message(&response.body)
            .map(|message| format!(": {}", http::redact(&message, api_key)))
            .unwrap_or_default();
        format!(
            "{provider} sent an answer Hexternal couldn't read (HTTP {}){snippet}.",
            response.status
        )
    })
}

// ---------------------------------------------------------------------------
// OpenAI

/// OpenAI's current `gpt-transcribe` takes `languages[]`, not `language`, and
/// reports detected languages as `languages: [{code}]`. The deprecated
/// Whisper-lineage models keep `language` and return only `text`.
fn openai(request: &ProviderRequest<'_>, wav: &[u8]) -> Result<CloudResult, String> {
    let provider = request.provider.info().name;
    let key = request.api_key.unwrap_or("").trim();
    let auth = format!("Bearer {key}");
    let current = request.model.starts_with("gpt-transcribe");
    let hint = language_hint(request.language);
    let terms = clean_terms(request.terms);
    let prompt = vocabulary_prompt(&terms);
    let mut parts = vec![Part::Text {
        name: "model",
        value: request.model,
    }];
    if current {
        if let Some(language) = hint {
            parts.push(Part::Text {
                name: "languages[]",
                value: language,
            });
        }
        for term in &terms {
            // OpenAI rejects `keywords[]` entries containing these characters
            // (the whole request, not just the term); skip such a term rather
            // than fail a dictation over a stray vocabulary entry.
            if !term.contains(['<', '>', '\n', '\r']) {
                parts.push(Part::Text {
                    name: "keywords[]",
                    value: term,
                });
            }
        }
    } else {
        if let Some(language) = hint {
            parts.push(Part::Text {
                name: "language",
                value: language,
            });
        }
        if let Some(prompt) = &prompt {
            parts.push(Part::Text {
                name: "prompt",
                value: prompt.as_str(),
            });
        }
    }
    parts.push(file_part("file", wav));
    let (content_type, body) = http::multipart(&parts);
    let url = http::join_url(request.base_url, "/audio/transcriptions");
    let response = http::send(
        "POST",
        &url,
        &[("Authorization", auth.as_str())],
        Some(&content_type),
        &body,
        http::REQUEST_TIMEOUT,
    )?;
    let response = require_ok(provider, response, Some(key))?;
    let answer: OpenAiAnswer = parse(provider, &response, Some(key))?;
    Ok(CloudResult {
        text: answer.text.trim().to_owned(),
        language: answer
            .languages
            .into_iter()
            .next()
            .map(|language| language.code)
            .or(answer.language)
            .or_else(|| hint.map(str::to_owned)),
        segments: Vec::new(),
        words: Vec::new(),
    })
}

#[derive(Deserialize)]
struct OpenAiAnswer {
    #[serde(default)]
    text: String,
    #[serde(default)]
    languages: Vec<OpenAiLanguage>,
    #[serde(default)]
    language: Option<String>,
}

#[derive(Deserialize)]
struct OpenAiLanguage {
    #[serde(default)]
    code: String,
}

// ---------------------------------------------------------------------------
// OpenAI-compatible: Groq, Mistral, Together, Custom

fn openai_compatible(request: &ProviderRequest<'_>, wav: &[u8]) -> Result<CloudResult, String> {
    let provider = request.provider.info().name;
    let key = request.api_key.unwrap_or("").trim();
    let auth = format!("Bearer {key}");
    let hint = language_hint(request.language);
    let sent_hint = hint.and_then(|language| compatible_language(request.provider, language));
    let terms = clean_terms(request.terms);
    let prompt = vocabulary_prompt(&terms);
    let mut parts = vec![Part::Text {
        name: "model",
        value: request.model,
    }];
    if let Some(language) = sent_hint {
        parts.push(Part::Text {
            name: "language",
            value: language,
        });
    } else if request.provider == ProviderId::Together {
        // Together's OpenAPI default for `language` is English; `auto` is its
        // documented spelling for detection.
        parts.push(Part::Text {
            name: "language",
            value: "auto",
        });
    }
    if request.provider == ProviderId::Mistral {
        // Mistral's vocabulary hint is a repeatable `context_bias` field.
        for term in &terms {
            parts.push(Part::Text {
                name: "context_bias",
                value: term,
            });
        }
    } else if let Some(prompt) = &prompt {
        // Groq, Together, and OpenAI-compatible servers accept a prompt.
        parts.push(Part::Text {
            name: "prompt",
            value: prompt.as_str(),
        });
    }
    parts.push(file_part("file", wav));
    let (content_type, body) = http::multipart(&parts);
    let url = http::join_url(request.base_url, "/audio/transcriptions");
    let mut headers: Vec<(&str, &str)> = Vec::new();
    if !key.is_empty() {
        headers.push(("Authorization", auth.as_str()));
    }
    let response = http::send(
        "POST",
        &url,
        &headers,
        Some(&content_type),
        &body,
        http::REQUEST_TIMEOUT,
    )?;
    let response = require_ok(provider, response, Some(key))?;
    let answer: CompatibleAnswer = parse(provider, &response, Some(key))?;
    Ok(CloudResult {
        text: answer.text.trim().to_owned(),
        language: answer
            .language
            .or_else(|| answer.detected_language)
            .or_else(|| sent_hint.map(str::to_owned)),
        segments: Vec::new(),
        words: Vec::new(),
    })
}

/// Language codes the OpenAI-compatible providers share, mapped from Hex's
/// catalog. Mistral takes two-letter ISO 639-1 only; Groq and Together
/// (Whisper-family) spell Tagalog `tl`; `nb` is `no` in most of them.
fn compatible_language(provider: ProviderId, language: &str) -> Option<&str> {
    let mapped = match language {
        "fil" => "tl",
        "nb" => "no",
        other => other,
    };
    if provider == ProviderId::Mistral && mapped.len() != 2 {
        return None;
    }
    Some(mapped)
}

#[derive(Deserialize)]
struct CompatibleAnswer {
    #[serde(default)]
    text: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    detected_language: Option<String>,
}

// ---------------------------------------------------------------------------
// OpenRouter

/// OpenRouter's native STT shape: JSON with an `input_audio` object whose
/// `data` is raw base64 (no data URL prefix) and whose `format` names the
/// container. One key reaches many upstream models, so the model slug picks
/// the provider behind the gateway.
fn openrouter(request: &ProviderRequest<'_>, wav: &[u8]) -> Result<CloudResult, String> {
    let provider = request.provider.info().name;
    let key = request.api_key.unwrap_or("").trim();
    let auth = format!("Bearer {key}");
    let hint = language_hint(request.language);
    let terms = clean_terms(request.terms);
    let mut body = serde_json::Map::new();
    body.insert(
        "model".into(),
        serde_json::Value::String(request.model.to_owned()),
    );
    body.insert(
        "input_audio".into(),
        serde_json::json!({
            "data": super::audio::base64(wav),
            "format": "wav",
        }),
    );
    if let Some(language) = hint {
        body.insert(
            "language".into(),
            serde_json::Value::String(language.to_owned()),
        );
    }
    if let Some(prompt) = vocabulary_prompt(&terms) {
        body.insert("prompt".into(), serde_json::Value::String(prompt));
    }
    let body = serde_json::Value::Object(body).to_string();
    let url = http::join_url(request.base_url, "/audio/transcriptions");
    let response = http::send(
        "POST",
        &url,
        &[("Authorization", auth.as_str())],
        Some("application/json"),
        body.as_bytes(),
        http::REQUEST_TIMEOUT,
    )?;
    let response = require_ok(provider, response, Some(key))?;
    let answer: CompatibleAnswer = parse(provider, &response, Some(key))?;
    Ok(CloudResult {
        text: answer.text.trim().to_owned(),
        language: answer
            .language
            .or_else(|| answer.detected_language)
            .or_else(|| hint.map(str::to_owned)),
        segments: Vec::new(),
        words: Vec::new(),
    })
}

// ---------------------------------------------------------------------------
// xAI Grok

fn xai(request: &ProviderRequest<'_>, wav: &[u8]) -> Result<CloudResult, String> {
    let provider = request.provider.info().name;
    let key = request.api_key.unwrap_or("").trim();
    let auth = format!("Bearer {key}");
    let hint = language_hint(request.language).map(|language| match language {
        // xAI documents Norwegian Bokmål as `nb`; Hex's catalog says `no`.
        "no" => "nb",
        other => other,
    });
    let terms = clean_terms(request.terms);
    // The API requires the file after every other field, and `format=true`
    // only applies when the language is known.
    let mut parts = vec![Part::Text {
        name: "model",
        value: request.model,
    }];
    if let Some(language) = hint {
        parts.push(Part::Text {
            name: "language",
            value: language,
        });
        parts.push(Part::Text {
            name: "format",
            value: "true",
        });
    }
    for term in terms.iter().filter(|term| term.chars().count() <= 50) {
        parts.push(Part::Text {
            name: "keyterm",
            value: term,
        });
    }
    parts.push(file_part("file", wav));
    let (content_type, body) = http::multipart(&parts);
    let url = http::join_url(request.base_url, "/v1/stt");
    let response = http::send(
        "POST",
        &url,
        &[("Authorization", auth.as_str())],
        Some(&content_type),
        &body,
        http::REQUEST_TIMEOUT,
    )?;
    let response = require_ok(provider, response, Some(key))?;
    let answer: XaiAnswer = parse(provider, &response, Some(key))?;
    Ok(CloudResult {
        text: answer.text.trim().to_owned(),
        language: answer.language.or_else(|| hint.map(str::to_owned)),
        segments: Vec::new(),
        words: answer
            .words
            .into_iter()
            .map(|word| TranscriptSegment {
                start_ms: seconds_to_ms(word.start),
                end_ms: seconds_to_ms(word.end),
                text: word.text,
            })
            .collect(),
    })
}

#[derive(Deserialize)]
struct XaiAnswer {
    #[serde(default)]
    text: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    words: Vec<XaiWord>,
}

#[derive(Deserialize)]
struct XaiWord {
    #[serde(default)]
    text: String,
    #[serde(default)]
    start: f64,
    #[serde(default)]
    end: f64,
}

// ---------------------------------------------------------------------------
// Deepgram

fn deepgram(request: &ProviderRequest<'_>, wav: &[u8]) -> Result<CloudResult, String> {
    let provider = request.provider.info().name;
    let key = request.api_key.unwrap_or("").trim();
    let auth = format!("Token {key}");
    let hint = language_hint(request.language);
    let terms = clean_terms(request.terms);
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("model", request.model);
    query.append_pair("smart_format", "true");
    query.append_pair("utterances", "true");
    match hint {
        Some(language) => {
            query.append_pair("language", deepgram_language(language));
        }
        None => {
            query.append_pair("detect_language", "true");
        }
    }
    if request.model.starts_with("nova-3") {
        for term in &terms {
            // Nova-3 keyterms are plain terms: no commas, semicolons, or
            // newlines. Skip a vocabulary entry that isn't one rather than
            // turning the whole request into a 400.
            if !term.contains([',', ';', '\n', '\r']) {
                query.append_pair("keyterm", term);
            }
        }
    }
    let url = format!(
        "{}?{}",
        http::join_url(request.base_url, "/listen"),
        query.finish()
    );
    let response = http::send(
        "POST",
        &url,
        &[("Authorization", auth.as_str())],
        Some("audio/wav"),
        wav,
        http::REQUEST_TIMEOUT,
    )?;
    let response = require_ok(provider, response, Some(key))?;
    let answer: DeepgramAnswer = parse(provider, &response, Some(key))?;
    let channel = answer
        .results
        .channels
        .into_iter()
        .next()
        .ok_or_else(|| format!("{provider} sent a transcript with no channel."))?;
    let alternative = channel
        .alternatives
        .into_iter()
        .next()
        .ok_or_else(|| format!("{provider} sent a transcript with no alternative."))?;
    let words = alternative
        .words
        .into_iter()
        .map(|word| TranscriptSegment {
            start_ms: seconds_to_ms(word.start),
            end_ms: seconds_to_ms(word.end),
            text: word.punctuated_word.unwrap_or(word.word),
        })
        .collect();
    let segments = answer
        .results
        .utterances
        .unwrap_or_default()
        .into_iter()
        .filter(|utterance| !utterance.transcript.trim().is_empty())
        .map(|utterance| TranscriptSegment {
            start_ms: seconds_to_ms(utterance.start),
            end_ms: seconds_to_ms(utterance.end),
            text: utterance.transcript.trim().to_owned(),
        })
        .collect();
    Ok(CloudResult {
        text: alternative.transcript.trim().to_owned(),
        language: channel
            .detected_language
            .or_else(|| hint.map(str::to_owned)),
        segments,
        words,
    })
}

/// Deepgram names a few languages differently from Hex's catalog.
fn deepgram_language(language: &str) -> &str {
    match language {
        "yue" => "zh-HK",
        "fil" => "tl",
        "nb" => "no",
        other => other,
    }
}

#[derive(Deserialize)]
struct DeepgramAnswer {
    #[serde(default)]
    results: DeepgramResults,
}

#[derive(Default, Deserialize)]
struct DeepgramResults {
    #[serde(default)]
    channels: Vec<DeepgramChannel>,
    #[serde(default)]
    utterances: Option<Vec<DeepgramUtterance>>,
}

#[derive(Deserialize)]
struct DeepgramChannel {
    #[serde(default)]
    alternatives: Vec<DeepgramAlternative>,
    #[serde(default)]
    detected_language: Option<String>,
}

#[derive(Deserialize)]
struct DeepgramAlternative {
    #[serde(default)]
    transcript: String,
    #[serde(default)]
    words: Vec<DeepgramWord>,
}

#[derive(Deserialize)]
struct DeepgramWord {
    #[serde(default)]
    word: String,
    #[serde(default)]
    punctuated_word: Option<String>,
    #[serde(default)]
    start: f64,
    #[serde(default)]
    end: f64,
}

#[derive(Deserialize)]
struct DeepgramUtterance {
    #[serde(default)]
    transcript: String,
    #[serde(default)]
    start: f64,
    #[serde(default)]
    end: f64,
}

// ---------------------------------------------------------------------------
// AssemblyAI Sync STT

fn assemblyai_sync(request: &ProviderRequest<'_>, wav: &[u8]) -> Result<CloudResult, String> {
    let provider = request.provider.info().name;
    let key = request.api_key.unwrap_or("").trim();
    let auth = key.to_owned();
    let hint = language_hint(request.language);
    let mut config = serde_json::Map::new();
    config.insert("timestamps".into(), serde_json::Value::Bool(true));
    if let Some(language) = hint.and_then(assemblyai_language) {
        config.insert(
            "language_codes".into(),
            serde_json::Value::Array(vec![serde_json::Value::String(language.to_owned())]),
        );
    }
    let config = serde_json::Value::Object(config).to_string();
    let (content_type, body) = http::multipart(&[
        Part::Json {
            name: "config",
            value: &config,
        },
        file_part("audio", wav),
    ]);
    let url = http::join_url(request.base_url, "/transcribe");
    let response = http::send(
        "POST",
        &url,
        &[
            ("Authorization", auth.as_str()),
            ("X-AAI-Model", request.model),
        ],
        Some(&content_type),
        &body,
        http::REQUEST_TIMEOUT,
    )?;
    let response = require_ok(provider, response, Some(key))?;
    let answer: AssemblyAiAnswer = parse(provider, &response, Some(key))?;
    let language = answer
        .language
        .or_else(|| hint.and_then(assemblyai_language).map(str::to_owned));
    Ok(CloudResult {
        text: answer.text.trim().to_owned(),
        language,
        segments: Vec::new(),
        words: answer
            .words
            .into_iter()
            .map(|word| TranscriptSegment {
                start_ms: ms_to_ms(word.start.unwrap_or(0.0)),
                end_ms: ms_to_ms(word.end.unwrap_or(0.0)),
                text: word.text,
            })
            .collect(),
    })
}

/// Sync STT's 34 accepted codes; anything else is left to auto-detection
/// instead of sending a code the endpoint rejects.
fn assemblyai_language(language: &str) -> Option<&str> {
    const SUPPORTED: &[&str] = &[
        "en", "es", "de", "fr", "it", "pt", "tr", "nl", "sv", "no", "da", "fi", "hi", "vi", "he",
        "ur", "en_au", "en_uk", "ko", "ca", "gl", "ru", "ro", "et", "fa", "yue", "af", "mr", "zu",
        "xh", "nn", "ar", "ja", "zh",
    ];
    let code = match language {
        "nb" => "no",
        "fil" => return None,
        other => other,
    };
    SUPPORTED.contains(&code).then_some(code)
}

#[derive(Deserialize)]
struct AssemblyAiAnswer {
    #[serde(default)]
    text: String,
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    words: Vec<AssemblyAiWord>,
}

#[derive(Deserialize)]
struct AssemblyAiWord {
    #[serde(default)]
    text: String,
    #[serde(default)]
    start: Option<f64>,
    #[serde(default)]
    end: Option<f64>,
}

// ---------------------------------------------------------------------------
// ElevenLabs

fn elevenlabs(request: &ProviderRequest<'_>, wav: &[u8]) -> Result<CloudResult, String> {
    let provider = request.provider.info().name;
    let key = request.api_key.unwrap_or("").trim();
    let hint = language_hint(request.language);
    let mut parts = vec![
        Part::Text {
            name: "model_id",
            value: request.model,
        },
        Part::Text {
            name: "timestamps_granularity",
            value: "word",
        },
    ];
    if let Some(language) = hint {
        parts.push(Part::Text {
            name: "language_code",
            value: language,
        });
    }
    parts.push(file_part("file", wav));
    let (content_type, body) = http::multipart(&parts);
    let url = http::join_url(request.base_url, "/v1/speech-to-text");
    let response = http::send(
        "POST",
        &url,
        &[("xi-api-key", key)],
        Some(&content_type),
        &body,
        http::REQUEST_TIMEOUT,
    )?;
    let response = require_ok(provider, response, Some(key))?;
    let answer: ElevenLabsAnswer = parse(provider, &response, Some(key))?;
    Ok(CloudResult {
        text: answer.text.trim().to_owned(),
        language: answer.language_code.or_else(|| hint.map(str::to_owned)),
        segments: Vec::new(),
        words: answer
            .words
            .into_iter()
            .filter(|word| word.kind.as_deref().is_none_or(|kind| kind == "word"))
            .map(|word| TranscriptSegment {
                start_ms: seconds_to_ms(word.start.unwrap_or(0.0)),
                end_ms: seconds_to_ms(word.end.unwrap_or(0.0)),
                text: word.text,
            })
            .collect(),
    })
}

#[derive(Deserialize)]
struct ElevenLabsAnswer {
    #[serde(default)]
    text: String,
    #[serde(default)]
    language_code: Option<String>,
    #[serde(default)]
    words: Vec<ElevenLabsWord>,
}

#[derive(Deserialize)]
struct ElevenLabsWord {
    #[serde(default)]
    text: String,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    #[serde(default)]
    start: Option<f64>,
    #[serde(default)]
    end: Option<f64>,
}

// ---------------------------------------------------------------------------
// Shared helpers

fn file_part<'a>(name: &'a str, wav: &'a [u8]) -> Part<'a> {
    Part::File {
        name,
        filename: "audio.wav",
        content_type: "audio/wav",
        bytes: wav,
    }
}

/// The vocabulary terms worth sending: trimmed, non-empty, unique, and capped
/// so a huge list never overruns a provider's limit.
fn clean_terms(terms: &[String]) -> Vec<String> {
    const MAX_TERMS: usize = 100;
    let mut seen = std::collections::HashSet::new();
    terms
        .iter()
        .map(|term| term.trim().to_owned())
        .filter(|term| !term.is_empty())
        .filter(|term| seen.insert(term.to_ascii_lowercase()))
        .take(MAX_TERMS)
        .collect()
}

/// A small free-text prompt for providers that take one: names Hex should
/// spell the person's way. Kept short so it never dominates the audio.
fn vocabulary_prompt(terms: &[String]) -> Option<String> {
    if terms.is_empty() {
        return None;
    }
    let joined = terms.join(", ");
    Some(format!(
        "Names and terms that may appear in the speech: {joined}. Spell them exactly like this when heard."
    ))
}
