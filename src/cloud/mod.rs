//! Hybrid transcription: keep Hex's local speech model, or send dictation and
//! files to a cloud provider with your own API key.
//!
//! The local path stays exactly as it was. A provider is chosen in
//! [`crate::app_settings::ProviderSettings`] (`providers.active`); when it is
//! set, [`active`] is true and the dictation engine and transcription service
//! route a completed clip through [`transcribe`] instead of loading or running
//! a local model. With `active: None` nothing in this module runs.
//!
//! API keys live in the owner-only `providers.json` (or the provider's
//! environment variable), never in `settings.json` or `hex settings`. No audio
//! is kept by this module: samples become a WAV in memory, the provider
//! answers, and the transcript returns through the same History and paste path
//! as a local dictation. Only the clip the person just dictated is sent, only
//! while a provider is selected.

mod audio;
pub(crate) mod catalog;
mod gemini;
mod http;
mod providers;
mod result;
#[cfg(test)]
mod tests;

use std::sync::{OnceLock, RwLock};
use std::time::Instant;

pub(crate) use catalog::{ProviderId, ProviderSettings, label_for};
pub(crate) use result::CloudResult;

/// The provider and model this process is armed with. Kept separate from
/// [`ProviderSettings`] so a request never re-reads `settings.json`, and the
/// API key is resolved from [`secrets`] at request time so a key saved after
/// the switch takes effect at once.
#[derive(Clone, Debug, Default)]
struct Runtime {
    active: Option<Active>,
}

#[derive(Clone, Debug)]
struct Active {
    provider: ProviderId,
    model: String,
    base_url: Option<String>,
    label: String,
}

static RUNTIME: OnceLock<RwLock<Runtime>> = OnceLock::new();

fn runtime() -> &'static RwLock<Runtime> {
    RUNTIME.get_or_init(|| RwLock::new(Runtime::default()))
}

/// Applies the saved provider choice. Called from
/// [`crate::app_settings::AppSettings::apply_runtime_values`] so every settings
/// reload, `hex settings set`, and window edit takes effect in the running
/// process. With no active provider this restores local transcription.
pub(crate) fn apply(settings: &ProviderSettings) {
    let active = settings.active_provider().map(|provider| {
        let model = settings.model_for(provider);
        let base_url = settings.base_url_for(provider);
        Active {
            provider,
            label: label_for(provider, &model),
            model,
            base_url,
        }
    });
    let mut state = runtime().write().unwrap_or_else(|error| error.into_inner());
    state.active = active;
}

/// Whether a cloud provider is selected, with or without a key yet.
///
/// Dictation, startup, and readiness use this: choosing a provider means the
/// local model is not required. A missing key or incomplete Custom setup is
/// reported by [`transcribe`] with a message naming what is missing.
pub(crate) fn active() -> bool {
    runtime()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .active
        .is_some()
}

/// The selected provider, if any.
pub(crate) fn active_provider() -> Option<ProviderId> {
    runtime()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .active
        .as_ref()
        .map(|active| active.provider)
}

/// What History and status call the active provider, e.g.
/// `"OpenAI · gpt-transcribe"`, or `None` when transcription is local.
pub(crate) fn active_label() -> Option<String> {
    runtime()
        .read()
        .unwrap_or_else(|error| error.into_inner())
        .active
        .as_ref()
        .map(|active| active.label.clone())
}

fn setup_problem(active: &Active) -> Option<String> {
    let name = active.provider.info().name;
    if active.model.trim().is_empty() {
        return Some(format!("{name} needs a model id"));
    }
    if active.base_url.is_none() {
        return Some(format!("{name} needs a base URL"));
    }
    if active.provider != ProviderId::Custom && !secrets::has_key(active.provider) {
        return Some(format!(
            "{name} needs an API key. Add one in Settings › General › Cloud transcription."
        ));
    }
    None
}

/// One clip through the active cloud provider. Blocks; call it off the UI
/// and hotkey threads.
///
/// No provider call is logged with audio, text, or a key: the log line names
/// the provider and model, the clip length, and how long the answer took.
pub(crate) fn transcribe(samples: &[f32], language: &str) -> Result<CloudResult, String> {
    let (provider, model, base_url) = {
        let runtime = runtime().read().unwrap_or_else(|error| error.into_inner());
        let Some(active) = &runtime.active else {
            return Err("No cloud transcription provider is selected.".into());
        };
        if let Some(problem) = setup_problem(active) {
            return Err(problem);
        }
        (
            active.provider,
            active.model.clone(),
            active
                .base_url
                .clone()
                .expect("setup_problem checked the base URL"),
        )
    };
    let api_key = secrets::key(provider);
    if provider != ProviderId::Custom && api_key.is_none() {
        return Err(format!(
            "{} needs an API key. Add one in Settings › General › Cloud transcription.",
            provider.info().name
        ));
    }
    // Vocabulary hints are best-effort: the local vocabulary's saved terms
    // are passed to providers that accept a prompt or keyterms, never screen
    // text (which stays on this computer).
    let terms = crate::dictation::vocabulary::terms();
    let started = Instant::now();
    let result = providers::transcribe(&providers::ProviderRequest {
        provider,
        model: &model,
        api_key: api_key.as_deref(),
        base_url: &base_url,
        language: Some(language),
        terms: &terms,
        samples,
    });
    let elapsed_ms = started.elapsed().as_millis() as u64;
    match &result {
        Ok(result) => tracing::info!(
            provider = provider.as_str(),
            %model,
            audio_ms = samples.len() as u64 / 16,
            elapsed_ms,
            chars = result.text.chars().count(),
            "cloud transcription finished"
        ),
        Err(error) => tracing::warn!(
            provider = provider.as_str(),
            %model,
            audio_ms = samples.len() as u64 / 16,
            elapsed_ms,
            %error,
            "cloud transcription failed"
        ),
    }
    result
}

mod secrets;

/// The active provider's key for the Settings row: whether one is saved in the
/// private file, and whether the environment supplies one.
pub(crate) fn key_status(provider: ProviderId) -> KeyStatus {
    let saved = secrets::saved_key(provider).is_some();
    let environment = secrets::env_vars(provider)
        .into_iter()
        .any(|name| std::env::var(name).is_ok_and(|value| !value.trim().is_empty()));
    KeyStatus { saved, environment }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct KeyStatus {
    pub saved: bool,
    pub environment: bool,
}

impl KeyStatus {
    pub(crate) fn present(self) -> bool {
        self.saved || self.environment
    }
}

/// Saves a provider key in the owner-only private file. Empty removes it.
pub(crate) fn save_key(provider: ProviderId, key: &str) -> Result<(), String> {
    secrets::set_key(provider, key).map_err(|error| format!("{error:#}"))
}

/// Forgets the saved key; environment fallbacks still apply.
pub(crate) fn forget_key(provider: ProviderId) -> Result<(), String> {
    secrets::remove_key(provider).map_err(|error| format!("{error:#}"))
}
