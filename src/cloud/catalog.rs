//! The providers Hexternal knows and the models each one offers.
//!
//! A provider is one entry in Settings › General › Cloud transcription. The
//! model list is curated: the default is the one Hexternal recommends and
//! the rest are known IDs that work with the same wire adapter. A provider
//! whose API changes can still take any model id through `custom_model` (for
//! the OpenAI-compatible Custom provider), or through `hex settings set
//! providers.models '{"openai":"…"}'` for a known provider.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// A cloud speech-to-text provider. The wire name is the lowercase enum name
/// (`openai`, `assemblyai`, `elevenlabs`, …) and is what `settings.json`,
/// `hex settings`, and `providers.json` store.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    OpenAi,
    Gemini,
    Xai,
    Mistral,
    Groq,
    Deepgram,
    AssemblyAi,
    ElevenLabs,
    Together,
    OpenRouter,
    Custom,
}

impl ProviderId {
    pub(crate) const ALL: [Self; 11] = [
        Self::OpenAi,
        Self::Gemini,
        Self::Xai,
        Self::Mistral,
        Self::Groq,
        Self::Deepgram,
        Self::AssemblyAi,
        Self::ElevenLabs,
        Self::Together,
        Self::OpenRouter,
        Self::Custom,
    ];

    /// The value `settings.json` and `hex settings` use.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Gemini => "gemini",
            Self::Xai => "xai",
            Self::Mistral => "mistral",
            Self::Groq => "groq",
            Self::Deepgram => "deepgram",
            Self::AssemblyAi => "assemblyai",
            Self::ElevenLabs => "elevenlabs",
            Self::Together => "together",
            Self::OpenRouter => "openrouter",
            Self::Custom => "custom",
        }
    }

    /// Parses a wire name, case-insensitively. `local`/`off`/`none` mean
    /// "use the local model", the empty selection.
    pub(crate) fn parse(value: &str) -> Option<Self> {
        let normalized = value.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        if matches!(normalized.as_str(), "local" | "off" | "none" | "") {
            return None;
        }
        Self::ALL.into_iter().find(|provider| {
            provider.as_str() == normalized
                || matches!(
                    (provider, normalized.as_str()),
                    (Self::OpenAi, "open_ai")
                        | (Self::Xai, "grok")
                        | (Self::AssemblyAi, "assembly_ai")
                        | (Self::ElevenLabs, "eleven_labs")
                        | (Self::OpenRouter, "open_router")
                )
        })
    }

    pub(crate) const fn info(self) -> &'static ProviderInfo {
        &PROVIDERS[match self {
            Self::OpenAi => 0,
            Self::Gemini => 1,
            Self::Xai => 2,
            Self::Mistral => 3,
            Self::Groq => 4,
            Self::Deepgram => 5,
            Self::AssemblyAi => 6,
            Self::ElevenLabs => 7,
            Self::Together => 8,
            Self::OpenRouter => 9,
            Self::Custom => 10,
        }]
    }
}

/// How an adapter speaks to a provider. Several providers share a wire shape
/// (OpenAI-compatible multipart) and differ only in base URL, auth, and a
/// field or two.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Wire {
    /// `POST /audio/transcriptions`, multipart `file` + `model`, Bearer auth.
    /// OpenAI's current `gpt-transcribe` takes `languages[]`; older models
    /// take `language`.
    OpenAi,
    /// `POST /audio/transcriptions`, multipart `file` + `model` + `language`,
    /// Bearer auth: Groq, Mistral, Together, and Custom endpoints.
    OpenAiCompatible,
    /// `POST /v1/stt`, multipart, fields before `file`; Bearer auth.
    Xai,
    /// `POST /v1beta/models/{model}:generateContent`, JSON + inline base64.
    Gemini,
    /// `POST /v1/listen?…`, raw WAV body, `Authorization: Token`.
    Deepgram,
    /// `POST https://sync.assemblyai.com/v1/transcribe`, multipart `audio`
    /// and a JSON `config` part, raw-key auth and `X-AAI-Model`.
    AssemblyAiSync,
    /// `POST /v1/speech-to-text`, multipart, `xi-api-key`.
    ElevenLabs,
    /// `POST /api/v1/audio/transcriptions`, JSON with base64 `input_audio`.
    OpenRouter,
}

/// Everything fixed about a provider.
pub(crate) struct ProviderInfo {
    #[cfg_attr(not(test), allow(dead_code))]
    pub id: ProviderId,
    /// The name Settings and messages show.
    pub name: &'static str,
    /// The model sent when the person hasn't chosen one. Empty for Custom.
    pub default_model: &'static str,
    /// The models the Settings picker offers, default first (Custom: none).
    pub models: &'static [&'static str],
    /// Environment variables that can supply the key instead of the private
    /// `providers.json`. `HEXTERNAL_<ID>_API_KEY` is always also accepted.
    pub key_env: &'static [&'static str],
    /// The base URL the adapter appends its path to. Empty for Custom, which
    /// requires an explicit base URL.
    pub base_url: &'static str,
    pub wire: Wire,
}

pub(crate) static PROVIDERS: [ProviderInfo; 11] = [
    ProviderInfo {
        id: ProviderId::OpenAi,
        name: "OpenAI",
        default_model: "gpt-transcribe",
        models: &[
            "gpt-transcribe",
            "gpt-4o-transcribe",
            "gpt-4o-mini-transcribe",
            "whisper-1",
        ],
        key_env: &["OPENAI_API_KEY"],
        base_url: "https://api.openai.com/v1",
        wire: Wire::OpenAi,
    },
    ProviderInfo {
        id: ProviderId::Gemini,
        name: "Google Gemini",
        default_model: "gemini-transcribe-1",
        models: &[
            "gemini-transcribe-1",
            "gemini-3.5-transcribe",
            "gemini-helium",
        ],
        key_env: &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        base_url: "https://generativelanguage.googleapis.com",
        wire: Wire::Gemini,
    },
    ProviderInfo {
        id: ProviderId::Xai,
        name: "xAI Grok",
        default_model: "grok-voice-transcribe-2.0",
        models: &["grok-voice-transcribe-2.0"],
        key_env: &["XAI_API_KEY"],
        base_url: "https://api.grok.com",
        wire: Wire::Xai,
    },
    ProviderInfo {
        id: ProviderId::Mistral,
        name: "Mistral",
        default_model: "voxtral-mini-transcribe-3",
        models: &[
            "voxtral-mini-transcribe-3",
            "voxtral-mini-transcribe-3-0",
            "voxtral-small-transcribe-3-0",
        ],
        key_env: &["MISTRAL_API_KEY"],
        base_url: "https://api.mistral.ai/v1",
        wire: Wire::OpenAiCompatible,
    },
    ProviderInfo {
        id: ProviderId::Groq,
        name: "Groq",
        default_model: "whisper-large-v3-turbo",
        models: &["whisper-large-v3-turbo", "whisper-large-v3"],
        key_env: &["GROQ_API_KEY"],
        base_url: "https://api.groq.com/openai/v1",
        wire: Wire::OpenAiCompatible,
    },
    ProviderInfo {
        id: ProviderId::Deepgram,
        name: "Deepgram",
        default_model: "nova-3",
        models: &["nova-3", "nova-3-general", "nova-2", "enhanced"],
        key_env: &["DEEPGRAM_API_KEY"],
        base_url: "https://api.deepgram.com/v1",
        wire: Wire::Deepgram,
    },
    ProviderInfo {
        id: ProviderId::AssemblyAi,
        name: "AssemblyAI",
        default_model: "universal-3-6-pro",
        models: &["universal-3-6-pro"],
        key_env: &["ASSEMBLYAI_API_KEY"],
        base_url: "https://sync.assemblyai.com/v1",
        wire: Wire::AssemblyAiSync,
    },
    ProviderInfo {
        id: ProviderId::ElevenLabs,
        name: "ElevenLabs",
        default_model: "scribe_v3",
        models: &["scribe_v3", "scribe_v2", "scribe_v2_medical"],
        key_env: &["ELEVENLABS_API_KEY"],
        base_url: "https://api.elevenlabs.io",
        wire: Wire::ElevenLabs,
    },
    ProviderInfo {
        id: ProviderId::Together,
        name: "Together AI",
        default_model: "openai/whisper-large-v3",
        models: &["openai/whisper-large-v3"],
        key_env: &["TOGETHER_API_KEY"],
        base_url: "https://api.together.ai/v1",
        wire: Wire::OpenAiCompatible,
    },
    ProviderInfo {
        id: ProviderId::OpenRouter,
        name: "OpenRouter",
        default_model: "openai/gpt-transcribe",
        models: &[
            "openai/gpt-transcribe",
            "openai/whisper-large-v3",
            "openai/whisper-large-v3-turbo",
            "x-ai/grok-stt-2.0",
            "google/gemini-3.5-transcribe",
            "deepgram/nova-3",
            "elevenlabs/scribe-v3",
            "mistralai/voxtral-mini-transcribe-3-0",
            "assemblyai/universal-3-6-pro",
        ],
        key_env: &["OPENROUTER_API_KEY"],
        base_url: "https://openrouter.ai/api/v1",
        wire: Wire::OpenRouter,
    },
    ProviderInfo {
        id: ProviderId::Custom,
        name: "Custom (OpenAI-compatible)",
        default_model: "",
        models: &[],
        key_env: &[],
        base_url: "",
        wire: Wire::OpenAiCompatible,
    },
];

/// The provider's fixed facts. Panics only for an enum value absent from
/// [`PROVIDERS`], which the tests below rule out.
pub(crate) fn provider_info(id: ProviderId) -> &'static ProviderInfo {
    id.info()
}

/// The settings that choose a cloud provider. `active: None` is Hex's
/// original local transcription and leaves every existing behaviour alone.
///
/// Model overrides are kept per provider so switching away and back remembers
/// the choice. Custom's base URL and model are separate because they are
/// required rather than an override.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct ProviderSettings {
    /// The provider transcription uses; `None` runs the local speech model.
    pub active: Option<ProviderId>,
    /// Per-provider model overrides; missing means the provider default.
    pub models: BTreeMap<ProviderId, String>,
    /// Custom provider: the base URL up to `/v1` (its
    /// `/audio/transcriptions` is appended).
    pub custom_base_url: Option<String>,
    /// Custom provider: the model id sent to the endpoint.
    pub custom_model: Option<String>,
}

impl ProviderSettings {
    /// The selected cloud provider, or `None` for local transcription.
    pub(crate) fn active_provider(&self) -> Option<ProviderId> {
        self.active
    }

    /// The model `provider` will send: its saved override, its required
    /// Custom model, or its default.
    pub(crate) fn model_for(&self, provider: ProviderId) -> String {
        if provider == ProviderId::Custom {
            return self
                .custom_model
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .to_owned();
        }
        self.models
            .get(&provider)
            .map(|model| model.trim())
            .filter(|model| !model.is_empty())
            .unwrap_or(provider.info().default_model)
            .to_owned()
    }

    /// The base URL `provider` talks to, without a trailing slash. `None`
    /// when Custom has no URL yet.
    pub(crate) fn base_url_for(&self, provider: ProviderId) -> Option<String> {
        let url = if provider == ProviderId::Custom {
            self.custom_base_url.as_deref().unwrap_or("").trim()
        } else {
            provider.info().base_url
        };
        (!url.is_empty()).then(|| url.trim_end_matches('/').to_owned())
    }

    /// What went wrong with the current selection, if anything: the Settings
    /// note and the dictation error use the same words.
    pub(crate) fn setup_problem(&self) -> Option<String> {
        let provider = self.active?;
        if self.model_for(provider).is_empty() {
            return Some(format!("{} needs a model id", provider.info().name));
        }
        if self.base_url_for(provider).is_none() {
            return Some(format!("{} needs a base URL", provider.info().name));
        }
        None
    }
}

/// A short description of the active provider and model for History and
/// `hex status`: `"OpenAI · gpt-transcribe"`.
pub(crate) fn label_for(provider: ProviderId, model: &str) -> String {
    let name = provider.info().name;
    if model.trim().is_empty() {
        name.to_owned()
    } else {
        format!("{name} · {model}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_provider_id_has_its_own_info_entry() {
        for (index, provider) in ProviderId::ALL.into_iter().enumerate() {
            assert_eq!(provider.info().id, provider);
            assert_eq!(provider, PROVIDERS[index].id);
            assert_eq!(ProviderId::parse(provider.as_str()), Some(provider));
        }
        assert_eq!(ProviderId::parse("local"), None);
        assert_eq!(ProviderId::parse("none"), None);
        assert_eq!(ProviderId::parse(""), None);
        assert_eq!(ProviderId::parse("grok"), Some(ProviderId::Xai));
        assert_eq!(ProviderId::parse("OpenAI"), Some(ProviderId::OpenAi));
    }

    #[test]
    fn known_providers_always_offer_their_default_model_first() {
        for provider in ProviderId::ALL {
            let info = provider.info();
            if provider == ProviderId::Custom {
                assert!(info.models.is_empty());
                assert!(info.base_url.is_empty());
                continue;
            }
            assert_eq!(info.models.first().copied(), Some(info.default_model));
            assert!(!info.base_url.is_empty());
            assert!(!info.key_env.is_empty(), "{} has no env key", info.name);
            assert!(info.base_url.starts_with("https://"));
        }
    }

    #[test]
    fn the_default_is_local_and_nothing_is_configured() {
        let settings = ProviderSettings::default();
        assert_eq!(settings.active_provider(), None);
        assert_eq!(settings.setup_problem(), None);
    }

    #[test]
    fn a_known_provider_uses_its_default_or_its_saved_override() {
        let mut settings = ProviderSettings {
            active: Some(ProviderId::OpenAi),
            ..Default::default()
        };
        assert_eq!(settings.model_for(ProviderId::OpenAi), "gpt-transcribe");
        settings
            .models
            .insert(ProviderId::OpenAi, "gpt-4o-transcribe".into());
        assert_eq!(settings.model_for(ProviderId::OpenAi), "gpt-4o-transcribe");
        settings.models.insert(ProviderId::OpenAi, "   ".into());
        assert_eq!(settings.model_for(ProviderId::OpenAi), "gpt-transcribe");
        assert_eq!(
            settings.base_url_for(ProviderId::OpenAi).as_deref(),
            Some("https://api.openai.com/v1")
        );
    }

    #[test]
    fn custom_needs_a_base_url_and_a_model() {
        let mut settings = ProviderSettings {
            active: Some(ProviderId::Custom),
            ..Default::default()
        };
        assert_eq!(
            settings.setup_problem().as_deref(),
            Some("Custom (OpenAI-compatible) needs a model id")
        );
        settings.custom_model = Some("whisper-1".into());
        assert_eq!(
            settings.setup_problem().as_deref(),
            Some("Custom (OpenAI-compatible) needs a base URL")
        );
        settings.custom_base_url = Some("http://127.0.0.1:8000/v1/".into());
        assert_eq!(settings.setup_problem(), None);
        assert_eq!(
            settings.base_url_for(ProviderId::Custom).as_deref(),
            Some("http://127.0.0.1:8000/v1")
        );
    }

    #[test]
    fn provider_settings_round_trip_as_json() {
        let settings = ProviderSettings {
            active: Some(ProviderId::Deepgram),
            models: BTreeMap::from([(ProviderId::Deepgram, "nova-2".into())]),
            custom_base_url: Some("http://localhost:8000/v1".into()),
            custom_model: Some("local-whisper".into()),
        };
        let json = serde_json::to_string(&settings).unwrap();
        let back: ProviderSettings = serde_json::from_str(&json).unwrap();
        assert_eq!(back, settings);
        assert!(json.contains("\"active\":\"deepgram\""));
        assert!(json.contains("\"deepgram\":\"nova-2\""));
    }

    #[test]
    fn a_label_names_the_provider_and_model() {
        assert_eq!(
            label_for(ProviderId::OpenAi, "gpt-transcribe"),
            "OpenAI · gpt-transcribe"
        );
        assert_eq!(label_for(ProviderId::Xai, ""), "xAI Grok");
    }
}
