//! Google Gemini's transcription API.
//!
//! The dedicated `gemini-transcribe-1` model (and its `gemini-3.5-transcribe`
//! predecessor) transcribes through `generateContent`: inline base64 audio in
//! `contents[].parts[]`, with `generationConfig.audioTranscriptionConfig`
//! asking for verbatim text, word timings, and the vocabulary. General
//! Gemini models can transcribe too, but only through a prompt, and return
//! plain text parts instead of an `audioTranscription` object.

use serde::Deserialize;

use super::audio::base64;
use super::http;
use super::providers::ProviderRequest;
use super::result::{CloudResult, duration_to_ms};
use crate::transcription::transcript::TranscriptSegment;

/// Whether `model` is a dedicated speech-to-text model rather than a general
/// Gemini model that transcribes via a prompt.
fn is_transcribe_model(model: &str) -> bool {
    model.starts_with("gemini-transcribe") || model.starts_with("gemini-3.5-transcribe")
}

pub(crate) fn transcribe(request: &ProviderRequest<'_>, wav: &[u8]) -> Result<CloudResult, String> {
    let provider = request.provider.info().name;
    let key = request.api_key.unwrap_or("").trim();
    let hint = request
        .language
        .map(str::trim)
        .filter(|language| !language.is_empty() && !language.eq_ignore_ascii_case("auto"));
    let terms = clean_terms(request.terms);
    let model = request.model.trim().trim_start_matches("models/");
    let dedicated = is_transcribe_model(model);
    let audio = serde_json::json!({
        "inlineData": {
            "mimeType": "audio/wav",
            "data": base64(wav),
        }
    });
    let parts = if dedicated {
        vec![audio]
    } else {
        vec![
            serde_json::json!({ "text": general_prompt(hint, &terms) }),
            audio,
        ]
    };
    let mut generation = serde_json::Map::new();
    if dedicated {
        let mut config = serde_json::Map::new();
        config.insert("mode".into(), serde_json::Value::String("VERBATIM".into()));
        config.insert("wordTimestamp".into(), serde_json::Value::Bool(true));
        config.insert("diarization".into(), serde_json::Value::Bool(false));
        if let Some(language) = hint {
            config.insert(
                "languageCodes".into(),
                serde_json::Value::Array(vec![serde_json::Value::String(language.to_owned())]),
            );
        }
        if !terms.is_empty() {
            config.insert(
                "customVocabulary".into(),
                serde_json::Value::Array(
                    terms
                        .iter()
                        .map(|term| serde_json::Value::String(term.clone()))
                        .collect(),
                ),
            );
        }
        generation.insert(
            "audioTranscriptionConfig".into(),
            serde_json::Value::Object(config),
        );
    }
    let mut body = serde_json::Map::new();
    body.insert("contents".into(), serde_json::json!([{ "parts": parts }]));
    if !generation.is_empty() {
        body.insert(
            "generationConfig".into(),
            serde_json::Value::Object(generation),
        );
    }
    let body = serde_json::Value::Object(body).to_string();
    let url = http::join_url(
        request.base_url,
        &format!("/v1beta/models/{model}:generateContent"),
    );
    let response = http::send(
        "POST",
        &url,
        &[("x-goog-api-key", key)],
        Some("application/json"),
        body.as_bytes(),
        http::REQUEST_TIMEOUT,
    )?;
    if !response.ok() {
        return Err(http::provider_error(
            provider,
            response.status,
            &response.body,
            Some(key),
        ));
    }
    let answer: GeminiAnswer = serde_json::from_str(&response.body).map_err(|_| {
        let snippet = http::error_message(&response.body)
            .map(|message| format!(": {}", http::redact(&message, Some(key))))
            .unwrap_or_default();
        format!("{provider} sent an answer Hexternal couldn't read{snippet}.")
    })?;
    let candidate = answer
        .candidates
        .into_iter()
        .next()
        .ok_or_else(|| format!("{provider} returned no transcript."))?;
    let mut parts = candidate.content.parts;
    if dedicated {
        let transcriptions: Vec<AudioTranscription> = parts
            .iter_mut()
            .filter_map(|part| part.audio_transcription.take())
            .collect();
        let text = transcriptions
            .iter()
            .map(|transcription| transcription.text.trim().to_owned())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let language = transcriptions
            .iter()
            .find_map(|transcription| transcription.language_code.clone());
        let words: Vec<TranscriptSegment> = transcriptions
            .iter()
            .flat_map(|transcription| transcription.words.iter())
            .map(|word| TranscriptSegment {
                start_ms: duration_to_ms(&word.start_offset),
                end_ms: duration_to_ms(&word.end_offset),
                text: word.word.clone(),
            })
            .collect();
        let text = if text.is_empty() {
            // SMART-mode voice edits can clear audioTranscription.text; use
            // the plain text parts as a fallback.
            join_text_parts(&parts)
        } else {
            text
        };
        Ok(CloudResult {
            text,
            language: language.or_else(|| hint.map(str::to_owned)),
            segments: Vec::new(),
            words,
        })
    } else {
        Ok(CloudResult {
            text: join_text_parts(&parts),
            language: hint.map(str::to_owned),
            segments: Vec::new(),
            words: Vec::new(),
        })
    }
}

fn join_text_parts(parts: &[GeminiPart]) -> String {
    parts
        .iter()
        .filter_map(|part| part.text.as_deref())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_owned()
}

fn general_prompt(language: Option<&str>, terms: &[String]) -> String {
    let mut prompt = String::from(
        "Transcribe the speech in this audio verbatim, with punctuation and capitalization. Return only the transcript text; no commentary, labels, or quotation marks.",
    );
    if let Some(language) = language {
        prompt.push_str(&format!(" The speech is in {language}."));
    }
    if !terms.is_empty() {
        prompt.push_str(&format!(
            " Spell these names and terms exactly like this when heard: {}.",
            terms.join(", ")
        ));
    }
    prompt
}

fn clean_terms(terms: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    terms
        .iter()
        .map(|term| term.trim().to_owned())
        .filter(|term| !term.is_empty())
        .filter(|term| seen.insert(term.to_ascii_lowercase()))
        .take(100)
        .collect()
}

#[derive(Deserialize)]
struct GeminiAnswer {
    #[serde(default)]
    candidates: Vec<GeminiCandidate>,
}

#[derive(Deserialize)]
struct GeminiCandidate {
    #[serde(default)]
    content: GeminiContent,
}

#[derive(Default, Deserialize)]
struct GeminiContent {
    #[serde(default)]
    parts: Vec<GeminiPart>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GeminiPart {
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    audio_transcription: Option<AudioTranscription>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AudioTranscription {
    #[serde(default)]
    text: String,
    #[serde(default)]
    language_code: Option<String>,
    #[serde(default)]
    words: Vec<TranscriptionWord>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TranscriptionWord {
    #[serde(default)]
    word: String,
    #[serde(default)]
    start_offset: String,
    #[serde(default)]
    end_offset: String,
}
