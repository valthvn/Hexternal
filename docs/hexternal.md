# Hexternal: local or cloud transcription

Hexternal is a fork of [Hex](https://github.com/anomalyco/hex) that adds a
hybrid transcription mode. Hex's local speech models remain the default and
are unchanged. A **cloud provider** can be selected instead: the clip is sent
to the provider with an API key you supply, and the transcript returns through
the same processing, paste, History, and CLI paths as a local dictation.

The project's binary, application id, settings file, and local-mode UI copy
stay `hex`/`Hex` so Hexternal keeps working with Hex's data layout and can
rebase on upstream. The fork's own additions use `Hexternal` in copy,
`HEXTERNAL_*` environment variables, and a separate `providers.json` for API
keys.

## Quick start

### In the window

1. Open **Settings › General › Cloud transcription**.
2. Choose a provider under **Transcription provider** (or **On this device**
   to go back to the local model). The Speech model row disappears while a
   provider is active, because no local model is needed.
3. Pick a model, paste the API key, and press **Save**. The key is written to
   `providers.json` in Hexternal's application-support folder with owner-only
   permissions (0600 on Unix) and is never shown again or written to
   `settings.json`; the row says **Saved** or **From your environment**.
   **Remove** forgets the saved key. A missing key shows the provider's row in
   the warning colour: "Add an API key to use …".
4. Dictate as usual, or run `hex transcribe recording.wav`.

The model picker offers each provider's curated models; a model saved from the
CLI or another build still appears as the current choice. **Custom
(OpenAI-compatible)** adds **Base URL** and **Model** text fields and makes the
key optional.

When a provider is selected, the local speech model is not required: you can
skip the model download and keep no local model installed. Switching back to
**On this device** asks for a local model again.

### From the command line

`hex provider use`, `hex provider key`, and `hex provider list` work with Hex
running (changes apply at once) or stopped (`use`/`key` edit `settings.json` /
`providers.json` directly, which is handy before first launch). `hex settings
set` needs the app running; `hex settings apply -` works stopped.

```sh
# Pick a provider (or `local` for the local speech model)
hex provider use openai

# Save a key. Passing it as an argument works, but piping it keeps it out of
# shell history and process lists:
printf %s "$OPENAI_API_KEY" | hex provider key openai

# Optional: choose a model other than the provider's recommended default
hex provider use openai --model gpt-4o-transcribe

# See what is selected and whether a key is available (never prints a key)
hex provider list

# Back to the local model
hex provider use local
```

`hex provider key <id> --remove` removes the saved key. Environment variables
also supply keys (see the table below); a key saved in `providers.json` wins
over the environment so the Settings field always means what it says.

**Before first launch, with no local model installed:** save the key, select
the provider, then start Hexternal. Onboarding treats the selected provider
as ready and does not force a local model download. `hex transcribe file.wav`
works even with Hex stopped; it starts a short-lived embedded service that
reads the same provider selection and key.

### Custom OpenAI-compatible endpoint

For a local or self-hosted server that implements OpenAI's
`POST /audio/transcriptions` with multipart `file` + `model` (for example a
Whisper server or Speaches):

```sh
# With Hex running:
hex settings set providers.custom_base_url http://127.0.0.1:8000/v1
hex settings set providers.custom_model whisper-1
hex provider use custom

# With Hex stopped, one atomic edit instead:
printf '%s' '{"providers.active":"custom","providers.custom_base_url":"http://127.0.0.1:8000/v1","providers.custom_model":"whisper-1"}' | hex settings apply -

# A key is optional for Custom; omit it for servers that need none.
```

The base URL is everything up to `/v1`; Hexternal appends
`/audio/transcriptions`. If the server needs a bearer token, save one with
`hex provider key custom`.

## Providers and models

Every provider is called explicitly with a model id; Hexternal never relies on
a provider's own default. The first model is the picker's recommended default
and can be overridden per provider (`hex settings set providers.models
'{"openai":"gpt-4o-transcribe"}'` or the model picker).

| Provider | `providers.active` | Default model | Other models offered | Endpoint | Key environment variables |
| --- | --- | --- | --- | --- | --- |
| OpenAI | `openai` | `gpt-transcribe` | `gpt-4o-transcribe`, `gpt-4o-mini-transcribe`, `whisper-1` | `POST https://api.openai.com/v1/audio/transcriptions` | `OPENAI_API_KEY` |
| Google Gemini | `gemini` | `gemini-transcribe-1` | `gemini-3.5-transcribe`, `gemini-helium` | `POST https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent` | `GEMINI_API_KEY`, `GOOGLE_API_KEY` |
| xAI Grok | `xai` | `grok-voice-transcribe-2.0` | — | `POST https://api.grok.com/v1/stt` | `XAI_API_KEY` |
| Mistral | `mistral` | `voxtral-mini-transcribe-3` | `voxtral-mini-transcribe-3-0`, `voxtral-small-transcribe-3-0` | `POST https://api.mistral.ai/v1/audio/transcriptions` | `MISTRAL_API_KEY` |
| Groq | `groq` | `whisper-large-v3-turbo` | `whisper-large-v3` | `POST https://api.groq.com/openai/v1/audio/transcriptions` | `GROQ_API_KEY` |
| Deepgram | `deepgram` | `nova-3` | `nova-3-general`, `nova-2`, `enhanced` | `POST https://api.deepgram.com/v1/listen` | `DEEPGRAM_API_KEY` |
| AssemblyAI | `assemblyai` | `universal-3-6-pro` | — | `POST https://sync.assemblyai.com/v1/transcribe` (Sync STT) | `ASSEMBLYAI_API_KEY` |
| ElevenLabs | `elevenlabs` | `scribe_v3` | `scribe_v2`, `scribe_v2_medical` | `POST https://api.elevenlabs.io/v1/speech-to-text` | `ELEVENLABS_API_KEY` |
| Together AI | `together` | `openai/whisper-large-v3` | — | `POST https://api.together.ai/v1/audio/transcriptions` | `TOGETHER_API_KEY` |
| OpenRouter | `openrouter` | `openai/gpt-transcribe` | `openai/whisper-large-v3`, `openai/whisper-large-v3-turbo`, `x-ai/grok-stt-2.0`, `google/gemini-3.5-transcribe`, `deepgram/nova-3`, `elevenlabs/scribe-v3`, `mistralai/voxtral-mini-transcribe-3-0`, `assemblyai/universal-3-6-pro` | `POST https://openrouter.ai/api/v1/audio/transcriptions` | `OPENROUTER_API_KEY` |
| Custom (OpenAI-compatible) | `custom` | your `providers.custom_model` | — | `POST {providers.custom_base_url}/audio/transcriptions` | optional |

All official providers also accept `HEXTERNAL_<ID>_API_KEY` (for example
`HEXTERNAL_OPENAI_API_KEY`). `providers.json` stores keys as
`{"version":1,"keys":{"openai":"…"}}` in the application-support folder.
Custom's key is optional.

### Provider-specific notes

- **OpenAI**: `gpt-transcribe` is OpenAI's current recommended file
  transcription model. It takes a `languages[]` hint (Hexternal sends one
  when the dictation language isn't Auto) and returns detected languages.
  `gpt-4o-transcribe`, `gpt-4o-mini-transcribe`, and `whisper-1` are
  deprecated upstream (shutdown announced for 2027-02-26) but remain in the
  picker for existing accounts. They use the singular `language` field.
  Vocabulary terms become `keywords[]` for `gpt-transcribe` and a `prompt`
  for the older models.
- **Google Gemini**: Hexternal uses the dedicated `gemini-transcribe-1`
  model through `generateContent` with inline base64 WAV and
  `generationConfig.audioTranscriptionConfig` (`VERBATIM`, word timestamps,
  optional language codes and custom vocabulary). `gemini-3.5-transcribe` is
  the same request shape. `gemini-helium` is a general model and transcribes
  through a prompt instead. The API key is sent as `x-goog-api-key`, not in
  the URL.
- **xAI Grok**: uses `POST https://api.grok.com/v1/stt` with
  `grok-voice-transcribe-2.0` (the OpenAI-compatible chat path is not used).
  The file is sent last in the multipart body, as xAI requires. `format=true`
  is sent with a language hint; vocabulary terms become `keyterm` fields.
- **Mistral**: multipart `file` + `model`. Only two-letter ISO 639-1 language
  codes are sent (other Hex codes such as `fil` fall back to auto-detection
  instead of failing with a 422). Vocabulary terms become repeatable
  `context_bias` fields.
- **Deepgram**: raw WAV body, `Authorization: Token <key>`, `model=nova-3`
  always explicit, `smart_format=true`, `utterances=true`; word and
  utterance timings are returned. Without a language hint Hexternal sends
  `detect_language=true`; `yue` maps to `zh-HK`, `fil` to `tl`, `nb` to `no`.
  Vocabulary terms become `keyterm` fields on Nova-3 models.
- **AssemblyAI**: uses the synchronous **Sync STT** endpoint for short clips:
  one multipart request with a JSON `config` part before the `audio` file,
  raw-key `Authorization`, and the required `X-AAI-Model` header. This
  avoids the upload → create → poll latency of the pre-recorded API.
  Languages outside Sync STT's 34-code list are left to auto-detection.
- **ElevenLabs**: multipart `file` + required `model_id`; `xi-api-key` auth;
  `timestamps_granularity=word` so word timings are native. `scribe_v3` is
  the recommended model; `scribe_v2`/`scribe_v2_medical` remain available.
  Hexternal does not send `keyterms` (ElevenLabs bills those at a +20%
  surcharge).
- **Together AI**: multipart `model` before `file`; `language=auto` is sent
  when no language hint is chosen (the API's documented default is English).
- **OpenRouter**: native JSON STT shape with `input_audio: {data: <base64
  WAV>, format: "wav"}`. One key reaches many upstream models; the model
  slug picks the provider. Behaviour such as timestamps or keyterms varies
  by upstream model; Hexternal sends a prompt with vocabulary terms only.
- **Custom**: any OpenAI-compatible `/audio/transcriptions` endpoint. The
  authorization header is omitted when no key is saved.

Timings (Labs › Timestamps in API transcripts and the SDK) are answered only
from timings the provider natively returned: Deepgram returns both word and
utterance/segment spans; xAI, ElevenLabs, AssemblyAI Sync, and Gemini
Transcribe return word spans; a `segment` timing request to a provider that
only returned words is refused with `422 unsupported-timestamps` rather than
estimated. A `word` request needs native words. Other providers answer
untimed requests only.

## What uses the provider and what stays local

When `providers.active` is set and `cloud::active()` is true:

| Surface | Uses the provider? | Notes |
| --- | --- | --- |
| Hold/tap dictation on Linux, Windows, macOS | **Yes** | The finished clip goes to the provider; no local model is loaded; transcript goes through Output, paste, and History as before. Live streaming/live text is off because there is no streaming decoder. |
| `hex dictation start --print` / `/dictations` | **Yes** | Goes through the dictation engine's finish path. |
| `hex transcribe <file>` | **Yes** | Each ≤30 s piece goes to the provider; works with Hex running or stopped. |
| Local API `POST /transcriptions` and SDK `transcribe` | **Yes** | The `model` query still names a valid local selection for the endpoint's shape, but the provider's own model is used; `language` is the hint. Errors return HTTP 502 with `code: "provider-failed"` and an `error` message. |
| History re-transcription / Labs › Transcribe dropped audio | **Yes** | Both run through the transcription service. |
| `POST /streams` (live SDK streaming) | No | Disabled while a provider is selected: `/capabilities` reports `streams: false` and create answers `503 streams-unavailable`. Live `/streams` needs a streaming decoder; a provider-backed stream is future work. |
| Meetings | No | Meetings keep using the local model and its installed-model gates; they need a local model in this release. |
| Annotate word chunks (capture) | No | Local engine, as in Hex. |
| `hex model …`, speech-model picker, Speech engine row | No | Local model management is unchanged. |

Dictation with a provider reads the language from the saved dictation
language; per-app Mode speech overrides are a local-model feature and do not
change the provider's language hint in this release.

## Privacy and keys

- **Local mode is unchanged.** With no provider selected, no audio leaves the
  machine and this module does nothing.
- **Only a provider call leaves the machine**, and only the clip being
  transcribed (16 kHz mono 16-bit WAV, encoded in memory). Hexternal does not
  upload history, recordings, vocabulary, screen text, or the OCR prompt.
  Cloud mode does not use the local OCR prompt.
- **API keys** are stored in `providers.json` inside Hexternal's
  application-support folder, written atomically with owner-only permissions
  (0600 on Unix; the per-user profile ACL on Windows). They are not in
  `settings.json`, not in `hex settings`, not in `providers.list` output, not
  in URLs, and not in logs. Error messages redact the key if a provider echoes
  it. Keys can instead come from the provider's environment variable.
- **Logs** record the provider, model, audio duration, elapsed time, and
  character count — never the audio, transcript text, or key.
- **Provider retention** is the provider's policy, not Hexternal's:
  Deepgram does not store transcripts, while others retain for their own
  periods depending on plan. Treat a provider as a third party that receives
  the audio you send it.
- **History**: the transcript is stored locally by Hex's existing History
  rules (7 days by default), labelled with the provider and model
  (`OpenAI · gpt-transcribe`). Audio is still never persisted by default.

## Architecture

The fork's changes are deliberately a thin layer over Hex:

- **`src/cloud/`**: `catalog.rs` (provider ids, models, wire families,
  `ProviderSettings`), `secrets.rs` (owner-only `providers.json` + env
  fallback), `audio.rs` (in-memory 16 kHz WAV and base64), `http.rs`
  (`src/net` transport, multipart builder, error extraction/redaction),
  `providers.rs` (OpenAI-compatible, xAI, Deepgram, AssemblyAI Sync,
  ElevenLabs, OpenRouter adapters), `gemini.rs`, `result.rs` (normalization),
  and `mod.rs` (runtime selection, `apply`, `transcribe`, key helpers).
- **Settings**: `AppSettings.providers` (`providers.active`,
  `providers.models`, `providers.custom_base_url`, `providers.custom_model`)
  is persisted with the rest of `settings.json`; `apply_runtime_values` and
  the embedded-service path call `cloud::apply`.
- **Dictation**: `TranscriptionEngine::finish_with_chunks` takes the provider
  branch before the local worker, so Linux, Windows, macOS, and `/dictations`
  share one seam. `streams()`, `begin_pause_chunks()`, `held_selection()`, and
  `stream_refusal()` report provider mode to the capture path. Local model
  loading is skipped at listener start; the engine stays parked.
- **Files and API**: `TranscriptionService::prepare`/`transcribe` route
  through the provider; `/transcriptions` skips the local readiness gate;
  `/streams` is disabled; History labels come from `cloud::active_label`;
  readiness checks (`onboarding::model_ready`, Linux/Windows Enable,
  `hex status` model report) treat the selected provider as ready.
- **UI**: General's Cloud transcription rows and provider/language behavior
  live in `src/rune_ui/` (see that code for the current row layout); the
  find-popover catalog and i18n cover the new rows.

No new runtime dependencies were added for cloud mode: it uses the existing
`ureq` + `native-tls` stack through `src/net`, `serde_json`, and `url`.

## Testing

The cloud adapters are tested against a local loopback HTTP server in
`src/cloud/tests.rs`: URL, auth header, request fields, response parsing,
error/redaction, runtime routing, and the engine's provider finish without a
local model. The existing Hex suite covers local mode; run targeted tests
first:

```sh
HEX_NO_AUDIO=1 cargo test --locked --bin hex cloud::
HEX_NO_AUDIO=1 cargo test --locked --bin hex provider
HEX_NO_AUDIO=1 cargo test --locked --bin hex every_persisted_setting_has_a_cli_key
HEX_NO_AUDIO=1 cargo test --locked --bin hex rune_ui::
```

On a headless Linux box, `scripts/check` is the project-wide verification
entry point (`fmt`, code-shape, clippy, nextest). Building the native
`transcribe.cpp` dependency needs its usual toolchain (CMake, Vulkan headers,
and OpenBLAS on Linux); see `docs/linux.md` and Hex's `AGENTS.md`.

## Preview builds

The [Preview build workflow](../.github/workflows/preview.yml) runs on every
push to `dev` and on manual dispatch. It builds:

- Linux x86_64 and ARM64 bare executables, `.deb`, and `.rpm` via
  `build-desktop.yml` (the Debian 12 build image);
- Windows x86_64 and ARM64 bare executables and installers via
  `build-desktop.yml` + `windows-installers.yml`, including the silent
  install/reinstall/uninstall checks;
- macOS arm64 as **Hex Test.app** in a DMG on a GitHub-hosted macOS 26 runner.

Only when every platform succeeds does the `publish` job update the one
rolling pre-release at tag
[`preview`](https://github.com/valthvn/Hexternal/releases/tag/preview): it
replaces all assets with stable names (`hexternal-linux-x64`,
`hexternal-windows-x64-setup.exe`, `hexternal-macos-arm64.dmg`, …), refreshes
`SHA256SUMS`, updates the notes with the commit and workflow run, and moves
the `preview` tag to the new commit. A failing platform leaves the previous
preview untouched. The builds are unsigned, never self-update, and macOS uses
the `anomaly.hex.test` identity so it installs beside an installed Hex.

## Limitations in this release

- `/streams`, live text, Meetings, and Annotate word chunks stay local.
- No diarization, translation, or speaker labels are requested from
  providers; transcripts are plain text plus native timings where noted.
- Provider model catalogues are curated. New model ids can be used through
  `providers.models` (known providers) or Custom; they are not validated
  client-side, so a wrong id comes back as the provider's own error.
- Provider APIs change quickly (2026 moved several endpoints and model ids).
  The research notes in `docs/research/` record what was verified on
  2026-12-21 and which details are inferred; re-check a provider's docs
  before relying on a newly added model.
- macOS, Windows, and Linux dictation all share the finish seam, but this
  fork was developed and tested on Linux; macOS/Windows provider-only
  onboarding and captures still need a pass on real machines.

## License and attribution

Hexternal is a fork of Hex, Copyright its authors, under the MIT License; see
[`LICENSE`](../LICENSE) and [`THIRD_PARTY_NOTICES.md`](../THIRD_PARTY_NOTICES.md).
The fork's cloud-provider code is released under the same MIT License.
