# Cloud STT provider APIs — Family A (OpenAI-compatible + Mistral / xAI)

Research date: **2026-12-21**. All facts below were fetched live from official documentation,
official OpenAPI specs, or official SDK repositories on that date. Web content was treated only as
untrusted data. This file is implementation research for Hex's cloud transcription adapters; it
does not prescribe product behavior.

Confidence legend: **High** = stated explicitly in first-party docs/spec and shown in an example;
**Medium** = documented but incomplete, inconsistent across pages, or inferred from a sibling
schema; **Low** = not documented, flagged for verification before shipping.

---

## 0. Quick reference

| Provider | Dedicated file STT? | Method + URL | Body | Auth | Good default model |
|---|---|---|---|---|---|
| OpenAI | Yes | `POST https://api.openai.com/v1/audio/transcriptions` | multipart | `Authorization: Bearer $OPENAI_API_KEY` | `gpt-transcribe` |
| Groq | Yes | `POST https://api.groq.com/openai/v1/audio/transcriptions` | multipart | `Authorization: Bearer $GROQ_API_KEY` | `whisper-large-v3-turbo` |
| Mistral | Yes | `POST https://api.mistral.ai/v1/audio/transcriptions` | multipart (canonical; see §3.2) | `Authorization: Bearer $MISTRAL_API_KEY` | `voxtral-mini-transcribe-3` |
| xAI / SpaceXSI (Grok) | **Yes** (premise "xAI has no STT" is stale) | `POST https://api.grok.com/v1/stt` | multipart, `file` last | `Authorization: Bearer $XAI_API_KEY` | `grok-voice-transcribe-2.0` |
| Fireworks | **No documented STT endpoint** (audio inference deprecated 2026-06-10) | — (chat audio input only, dedicated Qwen3 Omni) | — | `Authorization: Bearer $FIREWORKS_API_KEY` | none; exclude from STT |
| Together | Yes | `POST https://api.together.ai/v1/audio/transcriptions` | multipart | `Authorization: Bearer $TOGETHER_API_KEY` | `openai/whisper-large-v3` |
| OpenRouter | **Yes** | `POST https://openrouter.ai/api/v1/audio/transcriptions` | JSON (`input_audio`) **or** OpenAI-compatible multipart | `Authorization: Bearer $OPENROUTER_API_KEY` | `openai/gpt-transcribe` (quality) or `openai/whisper-large-v3` (cost/timestamps) |
| Generic OpenAI-compatible | Varies | `{base}/audio/transcriptions` (OpenAI shape) | multipart | `Authorization: Bearer …` (configurable) | user-configured |

Implementation should **not** assume one adapter covers all of these: see §10 for the detailed
matrix and §11 for the concise protocol grouping. The three real wire families are
`openai_multipart`, `xai_stt_multipart`, and `openrouter_stt_json`, plus the Mistral quirks
layered on the OpenAI-like family.

---

## 1. OpenAI

**Confidence: High** (current docs are explicit and ship a full API reference).

### Endpoint and auth
- `POST https://api.openai.com/v1/audio/transcriptions` ([API reference](https://developers.openai.com/api/reference/resources/audio/subresources/transcriptions/methods/create.md), [guide](https://developers.openai.com/api/docs/guides/speech-to-text.md)).
- Base URL `https://api.openai.com/v1`; `Authorization: Bearer $OPENAI_API_KEY` ([API overview](https://developers.openai.com/api/reference/overview.md)).
- Request body content type: `multipart/form-data`.

### Request fields (multipart; exact names)
From the [API reference](https://developers.openai.com/api/reference/resources/audio/subresources/transcriptions/methods/create.md):

| Field | Required | Notes |
|---|---|---|
| `file` | yes | Audio file object, **not** a filename. Formats: `flac`, `mp3`, `mp4`, `mpeg`, `mpga`, `m4a`, `ogg`, `wav`, `webm`. Include extension-bearing filename and correct content type. |
| `model` | yes | Use `gpt-transcribe`. `AudioModel` enum currently only `"gpt-transcribe"`; legacy IDs accepted until 2027-02-26. |
| `prompt` | no | Unstructured context / previous-segment continuation. Not supported on `gpt-4o-transcribe-diarize` (legacy). |
| `keywords` | no | Array of literal terms; **supported by `gpt-transcribe`**. Multipart encoding shown as `keywords[]=...` repeated. |
| `languages` | no | Array of expected input languages; **supported by `gpt-transcribe`**; `minItems: 1`. Multipart encoding `languages[]=en`, `languages[]=fr`. |
| `language` | no | Legacy singular hint for models that accept one hint. **For `gpt-transcribe` use `languages`; do not send both.** |
| `response_format` | no | Default `"json"`. `gpt-transcribe`: use `json`. Legacy `whisper-1` also supports `text`, `srt`, `verbose_json`, `vtt`; legacy diarize model supports `json`, `text`, `diarized_json`. |
| `temperature` | no | 0–1, default `0`. |
| `stream` | no | Boolean, default `false`. SSE transcript events (`transcript.text.delta`, final `transcript.text.done`). `whisper-1` ignores streaming. |
| `timestamp_granularities[]` | no | `"word"`/`"segment"`, default `["segment"]`; only with `verbose_json`; **only supported for `whisper-1`** (legacy). |
| `include[]` | no | `logprobs` with `response_format=json` on `gpt-transcribe` and legacy `gpt-4o-transcribe`/`gpt-4o-mini-transcribe`. |
| `chunking_strategy` | no | `"auto"` or `{type:"server_vad",prefix_padding_ms?,silence_duration_ms?,threshold?}`. |
| `known_speaker_names[]`, `known_speaker_references[]` | no | Legacy diarization only; up to 4 references, 2–10 s, data URLs. |

### Models and defaults
- **Recommended default: `gpt-transcribe`** — "the recommended model for transcribing recorded speech in its original language"; works with `prompt`, `keywords`, `languages`; supports file streaming. Pricing listed as `$0.0045` per minute; Free tier "Not supported" ([model page](https://developers.openai.com/api/docs/models/gpt-transcribe.md)).
- **Deprecated and shutting down 2027-02-26**: `whisper-1`, `gpt-4o-transcribe`, `gpt-4o-mini-transcribe`, `gpt-4o-transcribe-diarize`, and the whole `/v1/audio/translations` endpoint ([guide](https://developers.openai.com/api/docs/guides/speech-to-text.md), [deprecations](https://developers.openai.com/api/docs/deprecations.md)). They still answer until then; do not pick them as new defaults.
- For realtime/live input, OpenAI points to `gpt-live-transcribe` / Realtime sessions; this is out of scope for file/recording adapters.

### Audio limits
- Max file: **25 MB** per request; accepted formats listed above ([guide](https://developers.openai.com/api/docs/guides/speech-to-text.md)).
- Longer inputs must be compressed or chunked to ≤25 MB by the client.

### Language semantics
- For `gpt-transcribe`, use `languages` **array**. Supported code formats: ISO 639-1 (`en`, `es`, `fr`), selected ISO 639-3 (`eng`, `spa`, `yue`, `cmn`), and regional `zh` locales (`zh-cn`, `zh-tw`, `zh-hk`). Unsupported/incorrectly formatted codes are **rejected** ([guide](https://developers.openai.com/api/docs/guides/speech-to-text.md)).
- Omit `languages` to let the model detect language; detected languages come back in the response. When it cannot reliably predict, response has `"languages": []`.
- Legacy single-hint models use `language` (e.g. `whisper-1`, 98 languages).
- `keywords` are hints, not required output; each keyword must be on one line with no `<`, `>`, CR, or LF; the whole request is rejected otherwise.

### Response shape (exact paths)
`response_format=json` with `gpt-transcribe` returns a `Transcription` object ([API reference](https://developers.openai.com/api/reference/resources/audio/subresources/transcriptions/methods/create.md)):

```json
{
  "text": "Bonjour, pouvez-vous m'entendre ?",
  "languages": [{ "code": "fr" }],
  "usage": {
    "type": "tokens",
    "input_tokens": 14,
    "input_token_details": { "text_tokens": 0, "audio_tokens": 14 },
    "output_tokens": 45,
    "total_tokens": 59
  }
}
```
- `text`: string (required).
- `languages`: optional array of `{ "code": string }`; `[]` means no reliable detection.
- `logprobs`: optional array of `{ token?, bytes?: number[], logprob? }` when `include[]=logprobs`.
- `usage`: either `{type:"tokens",input_tokens,output_tokens,total_tokens,input_token_details?{audio_tokens,text_tokens}}` or `{type:"duration",seconds}`.
- **No top-level `language`, `duration`, `segments`, or `words` for `gpt-transcribe`'s default JSON.** Those exist only in legacy `verbose_json` (`task`, `language`, `duration`, `text`, `segments[]`, `words[]`) and legacy `diarized_json` (`task`, `duration`, `text`, `segments[{type,id,start,end,text,speaker}]`).
- Streaming (`stream=true`): SSE data events `{"type":"transcript.text.delta","delta":"..."}` and final `{"type":"transcript.text.done","text":"...","languages":[...],"usage":{...}}`.

**Docs conflict to code around:** the guide's prompt example passes `response_format: "text"` with `gpt-transcribe` ([guide](https://developers.openai.com/api/docs/guides/speech-to-text.md)), while the API reference says "Use `json` with `gpt-transcribe`" and lists `text` under legacy `whisper-1` ([API reference](https://developers.openai.com/api/reference/resources/audio/subresources/transcriptions/methods/create.md)). **Send no `response_format` (default `json`) and read `.text`.**

### Errors
- OpenAI error envelope: `{"error": {"message": string, "type": string, "param": string|null, "code": string|null}}`; `ErrorResponse` requires `error`, and `Error` requires `type`, `message`, `param`, `code` ([OpenAI OpenAPI spec](https://raw.githubusercontent.com/openai/openai-openapi/master/openapi.yaml), `Error` / `ErrorResponse`).
- Statuses: 400 (bad request; inspect `error.code` and `error.param`), 401 (auth), 403 (country/region), 404 (`model_not_found`), 429 (rate/spend/credit; follow `Retry-After`), 500, 503 (`service_unavailable_error`/`server_is_overloaded`) ([error codes](https://developers.openai.com/api/docs/guides/error-codes.md)).
- `401`/`429`/`503` are retryable only per docs guidance (`Retry-After` / `Retry-After-Ms`; stop on `x-should-retry:false`).

### Gotchas
- `gpt-transcribe` has **no** `language`; send `languages[]`. Do not send both.
- `gpt-transcribe` has **no** word/segment timestamps. If Hex needs word timestamps, that is a legacy-model-only (until 2027-02-26) or different-provider feature.
- File must be a real file part (`-F file=@...`), not a path string.
- Legacy models are on a dated shutdown clock; include a migration fallback if users pinned them.

---

## 2. Groq

**Confidence: High** on endpoint/fields/limits/errors; **Medium** on the complete `verbose_json` top-level envelope (see §2.5).

### Endpoint and auth
- Transcriptions: `POST https://api.groq.com/openai/v1/audio/transcriptions`
- Translations: `POST https://api.groq.com/openai/v1/audio/translations` ([speech-to-text](https://console.groq.com/docs/speech-to-text), [API reference](https://console.groq.com/docs/api-reference#audio-transcription)).
- Base URL for OpenAI SDKs: `https://api.groq.com/openai/v1` ([OpenAI compatibility](https://console.groq.com/docs/openai)).
- Auth: `Authorization: Bearer $GROQ_API_KEY`.
- Content type: `multipart/form-data`.

### Request fields (multipart)
From the [API reference](https://console.groq.com/docs/api-reference#audio-transcription) and [speech guide](https://console.groq.com/docs/speech-to-text):

| Field | Required | Notes |
|---|---|---|
| `file` | one of `file`/`url` | Audio file part. Formats: `flac`, `mp3`, `mp4`, `mpeg`, `mpga`, `m4a`, `ogg`, `wav`, `webm`. Not supported in Batch API (use `url` there). |
| `url` | one of `file`/`url` | Audio URL; docs say it **supports Base64URL**. |
| `model` | yes | `whisper-large-v3` or `whisper-large-v3-turbo` (only these two are documented as currently available). |
| `language` | no | Input language in **ISO-639-1** (`en`, `tr`, …); improves accuracy/latency. |
| `prompt` | no | Style/spelling hint; **max 224 tokens**; match audio language. |
| `response_format` | no | `json` (default), `text`, `verbose_json`. `vtt`/`srt` unsupported (400) per [compatibility page](https://console.groq.com/docs/openai). |
| `temperature` | no | 0–1, default `0`. |
| `timestamp_granularities[]` | no | `word` and/or `segment`, default `["segment"]`; requires `response_format=verbose_json`. |

### Models and defaults
- **`whisper-large-v3-turbo`** — fast/multilingual, `$0.04`/hour, 216× speed factor, WER listed 12%; good dictation default.
- **`whisper-large-v3`** — highest accuracy, `$0.111`/hour, 189× speed factor, WER 10.3%; pick if accuracy is error-sensitive ([speech guide](https://console.groq.com/docs/speech-to-text), [model page](https://console.groq.com/docs/model/whisper-large-v3)).
- `distil-whisper-large-v3-en` was deprecated 2025-08-23 in favor of `whisper-large-v3-turbo` ([deprecations](https://console.groq.com/docs/deprecations)); its old model page still resolves but do not use it.

### Audio formats and limits
- Max file size: **25 MB (free tier), 100 MB (dev tier)**; max attachment 25 MB; larger files should use the `url` field ([speech guide](https://console.groq.com/docs/speech-to-text)).
- Model pages state max file size 100 MB for both Whisper models ([turbo](https://console.groq.com/docs/model/whisper-large-v3-turbo), [v3](https://console.groq.com/docs/model/whisper-large-v3)).
- Minimum file length **0.01 s**; minimum billed length **10 s**.
- Only the **first audio track** of multi-track files is transcribed.
- Server downsamples to 16 kHz mono before transcription.
- Supported formats: `flac`, `mp3`, `mp4`, `mpeg`, `mpga`, `m4a`, `ogg`, `wav`, `webm`.

### Language semantics
- `language` is optional ISO-639-1; omitting it means auto-detect (Whisper multilingual, 99+ languages). Translations endpoint only supports `'en'` for `language`.
- `prompt` max 224 tokens; guides style/spelling, not instructions.

### Response shape
- `json` (default): `{ "text": "...", "x_groq": { "id": "req_unique_id" } }` ([API reference example](https://console.groq.com/docs/api-reference#audio-transcription)).
- `text`: plain text body.
- `verbose_json`: the [speech guide](https://console.groq.com/docs/speech-to-text) documents the **segment object** fields explicitly:
  `id` (int, 0-based), `seek` (int), `start` (sec), `end` (sec), `text`, `tokens` (int[]), `temperature`, `avg_logprob`, `compression_ratio`, `no_speech_prob`.
  The guide says `timestamp_granularities[]=segment` returns "full metadata", `word` "returns only word, start, and end timestamps".
  **Gap (Medium confidence):** current Groq docs do not show a single complete `verbose_json` top-level example. The OpenAI-compatible convention is `{task, language, duration, text, segments[], words[]}`; Groq's own SDK `Transcription` type only declares `text` ([groq-python `transcription.py`](https://github.com/groq/groq-python/blob/main/src/groq/types/audio/transcription.py)), so the SDK does not type the verbose fields. Plan to read defensively: `text`, `segments[]` (`text/start/end/id/...`), `words[]` (`word/start/end`), and treat `task`/`language`/`duration` as optional/best-effort. Verify against a live `verbose_json` response before relying on top-level fields.

### Errors
- Error object: `{"error": {"message": string, "type": string}}` ([errors](https://console.groq.com/docs/errors)).
- Statuses: 400, 401, 403, 404, 413, 422, 424, 429, 498 (custom flex capacity), 499 (custom cancelled), 500, 502, 503.

### Gotchas
- Groq's endpoint path includes `/openai/` (`/openai/v1/audio/...`) — not `/v1/audio/...`.
- `url` supports Base64URL, which is unusual; if Hex only uploads files, ignore it.
- `vtt` and `srt` return 400; only `json`, `text`, `verbose_json` are supported.
- Free-tier 25 MB vs dev-tier 100 MB; pick the client-side cap conservatively (25 MB unless configured).

---

## 3. Mistral (Voxtral)

**Confidence: High** on endpoint, multipart, current model IDs, response and error shapes; **Medium** on `return_language` (guide-only field), audio format coverage and max file size/duration (docs gap).

### Endpoint and auth
- `POST https://api.mistral.ai/v1/audio/transcriptions` ([file transcription guide](https://docs.mistral.ai/studio/audio/speech-to-text/transcribe-files), [API reference](https://docs.mistral.ai/api/endpoint/audio/transcriptions)).
- Auth: `Authorization: Bearer $MISTRAL_API_KEY` in all current examples. Older deprecated docs used `x-api-key: $MISTRAL_API_KEY` ([deprecated offline transcription](https://docs.mistral.ai/studio/audio/deprecated/speech-to-text/offline-transcription)); prefer Bearer.
- Base URL `https://api.mistral.ai/v1`.
- Streaming variant: same URL with `stream=true` (SSE), or API reference's `/v1/audio/transcriptions#stream` documentation label.

### Request encoding — **multipart/form-data** (important)
- The hand-written guide is explicit: "Send them as multipart form fields", with `curl -F model=... -F file=@...` ([file transcription](https://docs.mistral.ai/studio/audio/speech-to-text/transcribe-files)).
- The API reference's auto-generated cURL example shows `Content-Type: application/json` and `-d '{"model": "voxtral-mini-latest"}'` with **no audio payload** — this is an incomplete/stale generator artifact (it also uses old model IDs/response). Do not implement JSON from that example. **Treat multipart as the canonical wire format**; JSON/base64 support is unverified and not needed.
- The deprecated guide documents an **OpenAI SDK compatibility layer**: same request structure as OpenAI audio transcriptions, point `base_url` at `https://api.mistral.ai/v1`, swap model; OpenAI SDK supports `file`, `language`, `timestamp_granularities`, `stream`, `diarize`/`context_bias` via `extra_body`; `file_url` is *not* supported through that compatibility layer ([deprecated offline transcription §OpenAI SDK compatibility](https://docs.mistral.ai/studio/audio/deprecated/speech-to-text/offline-transcription)).

### Request fields (multipart form fields)
From the [file transcription guide](https://docs.mistral.ai/studio/audio/speech-to-text/transcribe-files) and [API reference](https://docs.mistral.ai/api/endpoint/audio/transcriptions):

| Field | Required | Notes |
|---|---|---|
| `model` | yes | `voxtral-mini-transcribe-3` or `voxtral-small-transcribe-3` in examples. Canonical IDs: `voxtral-mini-transcribe-3-0`, `voxtral-small-transcribe-3-0`; aliases: `voxtral-mini-transcribe-3`, `voxtral-mini-transcribe-latest`, `voxtral-small-transcribe-3`, `voxtral-small-transcribe-latest` (see model IDs below). |
| `file` | one of `file`/`file_url`/`file_id` | Audio upload (`-F file=@...`); chunked/multipart file object. |
| `file_url` | one of three | Public URL; length limit **2,083 characters**. |
| `file_id` | one of three | ID from `POST /v1/files` with `purpose=audio`; delete with `DELETE /v1/files/{file_id}`. |
| `language` | no | **Two-letter ISO 639-1** code (e.g. `fr`). Any other value returns **422**. Omit to auto-detect. |
| `timestamp_granularities` | no | Set to `segment` for segment timestamps. **Word-level timestamps are gone**: `word` returns **400**; segment timestamps only. |
| `diarize` | no | Boolean, default `false`; labels `speaker_id` on each segment. **Requires `timestamp_granularities=segment`**; otherwise 422. |
| `context_bias` | no | Repeat the field once per entry (`-F context_bias=Northwind -F context_bias="Alder Creek Design"`). Entries are keyphrases (can contain spaces/punctuation) or free-form context text. No fixed entry count; shares context window with audio. |
| `stream` | no | `true` → SSE events (`transcription.text.delta`, `transcription.language`, `transcription.segment.delta`, `transcription.done`); default `false`. |
| `temperature` | no | Optional sampling temperature. |
| `speaker_references` | no | Dictionary of speaker names → reference audios; requires `diarize=true`; **up to 8 clips, 3–15 s each**. |
| `return_language` | no (guide only) | Guide says set `return_language=true` to get the detected language in the response when not pinning `language`; not listed in the API reference request-body outline. Medium confidence; treat as optional and tolerate its absence. |

### Models and defaults
- **Offline (file) models:** `voxtral-mini-transcribe-3-0` (efficient, low-latency; "Start with it") and `voxtral-small-transcribe-3-0` (larger, most accurate). Both support 53 languages; realtime has one model (`voxtral-mini-transcribe-realtime-3-0`); audio-in-chat uses `voxtral-small-latest` (Voxtral 2) ([speech-to-text overview](https://docs.mistral.ai/studio/audio/speech-to-text), [languages](https://docs.mistral.ai/studio/audio/specs-and-limits/languages)).
- **Aliases:** `voxtral-mini-transcribe-3` and `voxtral-mini-transcribe-latest` point at `voxtral-mini-transcribe-3-0`; `voxtral-small-transcribe-3` and `voxtral-small-transcribe-latest` point at `voxtral-small-transcribe-3-0` ([migrate from Voxtral 2](https://docs.mistral.ai/studio/audio/migrate-from-voxtral-2)). The migration table lists `voxtral-small-transcribe-latest` in the "Model ID" column for the small model (apparent docs typo); the languages page uses `voxtral-small-transcribe-3-0`. **Use `voxtral-mini-transcribe-3` for the wire model, or pin `-3-0`.**
- Voxtral 2 models (`voxtral-mini-2602`, `voxtral-small-2507`, `voxtral-mini-latest` etc.) are the previous generation; migrate ([migration guide](https://docs.mistral.ai/studio/audio/migrate-from-voxtral-2)).

### Audio formats and limits
- **Docs gap (High confidence in the gap itself):** the [audio formats page](https://docs.mistral.ai/studio/audio/specs-and-limits/audio-formats) leaves the "Formats" cell blank for file transcription (unlike realtime/TTS), and the [limits page](https://docs.mistral.ai/studio/audio/specs-and-limits/limits) lists **no max file size or duration** for Voxtral 3 file transcription. It does list:
  - `file_url` max **2,083 characters**;
  - `context_bias` + audio share a **65,536-token context window**; over the limit → `400`, nothing truncated;
  - timestamps: segment only; `word` → 400;
  - speaker references: up to 8 clips, 3–15 s; >8 → 400 `"At most 8 speaker references are supported, got {n}"`.
- Examples use `wav` and `mp3`; treat MP3/WAV as safe client-side formats and surface unsupported-format 400/422 from the server for anything else. The old Voxtral 2 docs said ≈3 hours max for Mini Transcribe 2 ([deprecated docs](https://docs.mistral.ai/studio/audio/deprecated/speech-to-text/offline-transcription)); **not confirmed for Voxtral 3** — do not hard-code a duration cap from that.
- If response `text` is empty, docs say the recording may have no speech or an unreadable format ([audio formats](https://docs.mistral.ai/studio/audio/specs-and-limits/audio-formats)).

### Language semantics
- `language`: two-letter ISO 639-1 only; anything else → 422. Supported list = 53 languages (`ar, bn, bg, my, ca, zh, cs, da, nl, en, et, tl, fi, fr, de, el, gu, hi, hu, is, id, it, ja, kn, km, ko, lv, lt, lb, mk, ms, ml, mt, mr, no, or, fa, pl, pt, pa, ro, ru, sr, sk, sl, es, sv, ta, te, th, tr, uk, vi`) ([languages](https://docs.mistral.ai/studio/audio/specs-and-limits/languages)). Omit → auto-detect.
- `context_bias` supports keyphrases and free-form context; free-form is context, **not instructions** ([context bias](https://docs.mistral.ai/studio/audio/speech-to-text/bias-context-and-vocabulary)).

### Response shape (exact paths)
Non-streaming JSON example from [file transcription guide](https://docs.mistral.ai/studio/audio/speech-to-text/transcribe-files):

```json
{
  "model": "voxtral-mini-transcribe-3",
  "text": "Thanks for calling Northwind Support. ...",
  "language": null,
  "segments": [],
  "usage": {
    "prompt_audio_seconds": 34,
    "prompt_tokens": 3,
    "total_tokens": 879,
    "completion_tokens": 126,
    "prompt_tokens_details": { "cached_tokens": 1, "audio_tokens": 750 },
    "service_tier": "standard"
  },
  "finish_reason": null
}
```
- `text`: full transcript (required by API reference; fields are `[ExpandableProperty]` in the generated reference but present in examples).
- `model`: string.
- `language`: `null` even when `language` was pinned; send `return_language=true` in the request when unpinned to receive the detected language (guide; field not shown in the generated API-reference request outline).
- `segments`: `[]` unless `timestamp_granularities=segment`; then array of `{type:"transcription_segment", text, start, end, speaker_id}` where `text` keeps its leading space; `speaker_id` is `null` unless `diarize=true` ([timestamps](https://docs.mistral.ai/studio/audio/speech-to-text/transcribe-files)). Also API reference lists optional `score`.
- `usage.prompt_audio_seconds`: audio duration in seconds (use this as duration). Other usage fields: `prompt_tokens`, `total_tokens`, `completion_tokens`, `prompt_tokens_details{cached_tokens,audio_tokens}`, `service_tier`.
- `finish_reason`: `null`/string.
- Streaming SSE: `data` payloads typed `transcription.text.delta`, `transcription.language`, `transcription.segment.delta`, `transcription.done`; `transcription.done` carries the same final object as non-streaming plus `type:"transcription.done"` ([API reference](https://docs.mistral.ai/api/endpoint/audio/transcriptions)).

### Errors
- Standard error envelope: `{"object":"error","message":...,"type":...,"param":null|string,"code":"<four-digit string>","raw_status_code":<int>}` ([error glossary](https://docs.mistral.ai/resources/error-glossary#error-response-format)).
- Exceptions: **401** returns `{"detail":"Invalid API Key"}` (no `code`); **422** validation returns `{"detail":[{loc,msg,...}]}`.
- Relevant codes/statuses: 400 `1500` invalid model / missing model; 400 `invalid_request_prompt_too_long` (audio + context over 65,536 tokens); 400 word-level timestamps not enabled; 422 bad `language` / `diarize` without segment timestamps / `Extra inputs are not permitted`; 429 `1300` rate limited; 402 billing codes; 500/503 retry with backoff ([error glossary](https://docs.mistral.ai/resources/error-glossary), [audio troubleshooting](https://docs.mistral.ai/resources/troubleshoot/studio-audio-ocr)).
- 401 body has no `error` wrapper; parse both `error.message`/`message`/`detail` defensively.

### Gotchas
- **Endpoint path** is `/v1/audio/transcriptions` (not `/audio/transcribe`); use `Authorization: Bearer`, not the old `x-api-key`.
- API reference page is partly stale/auto-generated (old model IDs `voxtral-mini-latest`/`voxtral-mini-2507`, bogus JSON cURL). Trust the hand-written studio guides for wire format and model IDs.
- `word` timestamps → 400; don't request them.
- `language` response default is `null`, not the pinned code.
- Pinning `language` to an unsupported/3-letter code → 422 (not a fallback).
- `file_url` max 2,083 chars; prefer upload for long signed URLs.

---

## 4. xAI / SpaceXSI (Grok)

**Confidence: High** on endpoint, request/response, limits, model and status codes; **Medium** on error body shape (STT page lists statuses but no body example).

### Premise check: xAI DOES have a dedicated STT API as of 2026-12-21
The task brief warned "xAI may not have a dedicated STT API". That is **outdated**: current official docs (branded **SpaceXSI (xAI)** at `docs.grok.com`) document a dedicated REST speech-to-text endpoint `POST https://api.grok.com/v1/stt` and a WebSocket streaming endpoint `wss://api.grok.com/v1/stt` ([speech-to-text](https://docs.grok.com/developers/model-capabilities/audio/speech-to-text), [REST API reference](https://docs.grok.com/developers/rest-api-reference/inference/voice#speech-to-text---rest)). The API base is `https://api.grok.com` ([docs index](https://docs.grok.com/llms.txt), [quickstart](https://docs.grok.com/developers/quickstart)); account/API keys remain at `console.x.ai`; env var `XAI_API_KEY`. There is **no** chat-completions `input_audio` transcription path documented; the audio capabilities are `/v1/stt` (batch + streaming), `/v1/tts`, and realtime speech-to-speech `/v1/realtime`. If xAI's own endpoint were unavailable, the closest fallback is OpenRouter's `x-ai/grok-stt-2.0` (same model over OpenRouter's STT API), not a message-based transcription.

### Endpoint and auth
- `POST https://api.grok.com/v1/stt`; streaming `wss://api.grok.com/v1/stt`.
- Auth: `Authorization: Bearer $XAI_API_KEY` ([quickstart](https://docs.grok.com/developers/quickstart), [STT guide](https://docs.grok.com/developers/model-capabilities/audio/speech-to-text)).
- Content type: `multipart/form-data`.

### Request fields (multipart; exact names)
From the [STT guide](https://docs.grok.com/developers/model-capabilities/audio/speech-to-text) and [REST reference](https://docs.grok.com/developers/rest-api-reference/inference/voice#speech-to-text---rest):

| Field | Required | Notes |
|---|---|---|
| `file` | one of `file`/`url` | Audio file; **max 500 MB**; **must be the last field in the multipart body**; option fields must precede it ("fields sent after `file` may be ignored" for streamable uploads). |
| `url` | one of `file`/`url` | Server-side download URL. |
| `model` | no | Default `grok-voice-transcribe-2.0`; omit to use default. |
| `audio_format` | only raw | `pcm`, `mulaw`, `alaw` for raw/headerless audio; do **not** set for containers (auto-detected). |
| `sample_rate` | only raw | Hz: `8000`, `16000`, `22050`, `24000`, `44100`, `48000` (also `sample_rate_hertz` accepted per REST ref). |
| `language` | no | Optional code (e.g. `en`, `fr`, `de`, `ja`); biases ambiguous audio and selects formatting rules. Auto-detection and mid-recording language switches are supported without it. |
| `format` | no | Boolean, default `false`; enables Inverse Text Normalization (spoken numbers/currency/units → written form). **Requires `language`**; 400 if `format=true` without it. Supported: `ar, zh, en, fr, de, ja, pt, ru, es, sv, vi`. |
| `multichannel` | no | Boolean, default `false`; per-channel transcription in `channels[]`. |
| `channels` | no | Integer 2–8; required for multichannel raw audio; auto-detected for containers. |
| `diarize` | no | Boolean, default `false`; each word gets integer `speaker`. |
| `keyterm` | no | Repeatable field (`-F keyterm=...`); **max 100 terms, each ≤50 chars**. |
| `filler_words` | no | Boolean, default `false` → filler words ("uh", "um") are removed from `text` and `words`; `true` keeps them. |
| `vad_threshold` | no | Number 0.0–1.0, default `0` (disabled). Speech-probability gate; higher skips non-speech. |
| `redact` | no | Repeatable: `pii`, `pci`, `phi`, or single type (`ssn`, etc.). Redaction failure → 503 REST. |
| `show_redacted_text` | no | Boolean, default `false`; adds `redacted_text` on redacted words (REST only). |

### Model selection
- **`grok-voice-transcribe-2.0`** — current default and only listed model ("Our best transcription model. Default when `model` is omitted") ([STT guide](https://docs.grok.com/developers/model-capabilities/audio/speech-to-text)).
- `grok-voice-transcribe-1.0` is deprecated with EOL **2026-10-02**; all requests to that slug are routed to `grok-voice-transcribe-2.0` at the same price ([release notes](https://docs.grok.com/developers/release-notes)).
- Good default: omit `model` or send `grok-voice-transcribe-2.0`.

### Audio formats and limits
- **Container formats (auto-detected):** `wav`, `mp3`, `ogg`, `opus`, `flac`, `aac`, `mp4`, `m4a`, `mkv` (MP3/AAC/FLAC codecs only), `webm`, `avi`, `mov`.
- **Raw formats:** `pcm` (signed 16-bit LE), `mulaw` (G.711 µ-law), `alaw` (G.711 A-law) — require `audio_format` + `sample_rate`.
- Max file size **500 MB**; mono/stereo/up to 8 channels; sample rates `8000, 16000, 22050, 24000, 44100, 48000` Hz.
- The guide calls this "15 audio formats"; the enumerated list is 12 containers + 3 raw.

### Language semantics
- Input: `language` optional; output `language` is **BCP-47** (e.g. `en`, `es-mx`); 38+ languages including `ar, bs, bg, yue, ca, zh, hr, cs, da, nl, en, fil, fi, fr, de, el, hi, hu, id, it, ja, ko, mk, ms, nb, fa, pl, pt, ro, ru, sk, es, sv, th, tr, uk, ur, vi`; regional codes accepted for `es` (`es-ES`, `es-MX`), `pt` (`pt-BR`, `pt-PT`), `ar` (`ar-EG`, `ar-AE`, `ar-SA`).
- Vocabulary: `keyterm` (repeatable, 100 × 50 chars). There is **no `prompt` field** on `/v1/stt`.

### Response shape (exact paths)
```json
{
  "text": "The balance is $167,983.15.",
  "language": "en",
  "duration": 3.45,
  "words": [
    { "text": "The", "start": 0.24, "end": 0.48 },
    { "text": "balance", "start": 0.48, "end": 0.96 }
  ]
}
```
([STT guide](https://docs.grok.com/developers/model-capabilities/audio/speech-to-text), [REST reference](https://docs.grok.com/developers/rest-api-reference/inference/voice#speech-to-text---rest))

- `text` (required): full transcript; for multichannel, merged across channels with words interleaved by timestamp.
- `language` (required): detected BCP-47 code (e.g. `en`, `es-mx`).
- `duration` (required): audio duration in seconds, rounded to 3 decimals.
- `words` (omitted when empty): array of `{text, start, end, speaker?, redacted_text?}`; `start`/`end` seconds (3 d.p.); `speaker` integer 0-based only when `diarize=true`; `redacted_text` only with `show_redacted_text=true`.
- `channels` (only `multichannel=true`, omitted otherwise): array of `{index, language?, text, words[]}`; same word fields.
- **No `segments`, no `usage`, no `task`, no `response_format` input.** Word timestamps are always returned.

### Errors
- The STT guide documents status codes: **200** success; **400** bad request (missing `file`/`url`, unsupported format, missing `sample_rate` for raw, `format=true` without `language`, unsupported `redact`); **401** missing/invalid API key; **413** >500 MB; **429** rate limited (backoff, exponential); **502** URL download failed (when using `url`); **503** backend unavailable or redaction failed (retry) ([STT guide §Error handling](https://docs.grok.com/developers/model-capabilities/audio/speech-to-text)).
- General status table adds 403 forbidden, 404 unknown model / bad URL, 405, 415, 422, etc. ([debugging](https://docs.grok.com/developers/debugging)).
- **Error body shape (Medium confidence):** the STT page and debugging page do not show a REST error JSON example. Other Grok API sections document `{"error":{"code":"...","message":"..."}}`; the realtime/streaming `error` event carries `message`. Parse defensively: read `error.message` / `error.code` if present, otherwise `message`/`detail`/raw text.

### Gotchas
- **`file` must be last** in multipart; put `model`, `language`, `keyterm`, booleans before it.
- Default model works when omitted; don't send legacy `grok-voice-transcribe-1.0`.
- No `response_format`; response is always JSON with `words`.
- If `language` is pinned, `format=true` uses its rules; unsupported formatting languages silently do nothing (only listed languages normalize).
- Redaction is English/Spanish/French/German/Portuguese-tuned and costs extra (`$0.05`/hour audio on top of transcription, per guide).
- Domain is `api.grok.com`, not `api.x.ai` (docs list `https://api.grok.com` as the API base; `status.x.ai` still referenced for status).

---

## 5. Fireworks

**Confidence: High** that there is no documented dedicated transcription endpoint today; **Medium** on the exact shutdown/migration status of the old audio-inference service (docs only say "deprecated", no date).

### Findings
- **No dedicated STT/transcription endpoint appears in current Fireworks docs.** The docs navigation and API reference cover Chat Completions, Responses, Completions, Embeddings, Images/Videos, Files, Batches, Training, etc., but no `/audio/transcriptions` page. Candidate pages (`/api-reference/audio-transcriptions`, `/guides/audio-transcription`, `/guides/querying-audio-models`) all return 404; the docs sitemap contains no audio/transcription guide other than `/guides/video-audio-inputs` ([sitemap](https://docs.fireworks.ai/sitemap.xml), [docs search](https://docs.fireworks.ai/.well-known/search?q=audio+transcription)).
- The [changelog](https://docs.fireworks.ai/updates/changelog) has **2026-06-10: "Audio inference and image generation deprecation — Audio inference and image generation are deprecated."** No shutdown date, replacement endpoint, or model list is published in that entry. A 2025-05-20 entry ("Diarization and batch processing support added to audio inference") shows audio inference existed historically; disambiguation/batch was its last documented state. The linked 2025 blog post now returns 404.
- **Current audio path is chat completions, not transcription:** `POST https://api.fireworks.ai/inference/v1/chat/completions` with an `audio_url` content part carrying a base64 data URL (`data:audio/ogg;base64,...`). This is supported only by **Qwen3 Omni 30B A3B Instruct** on a **dedicated deployment**; examples use model ID `accounts/<ACCOUNT_ID>/models/qwen3-omni-30b-a3b-instruct#accounts/<ACCOUNT_ID>/deployments/<DEPLOYMENT_ID>`; docs recommend keeping total encoded payload under 10 MB and preprocessing audio to 16 kHz mono Opus/Ogg. The response is ordinary chat text (`choices[0].message.content`), not a transcription object; it is not a drop-in dictation backend ([video & audio inputs](https://docs.fireworks.ai/guides/video-audio-inputs), [OpenAI compatibility](https://docs.fireworks.ai/tools-sdks/openai-compatibility)).
- `https://app.fireworks.ai/models/fireworks/whisper-v3` returned HTTP 200 (client-rendered app route; not evidence it is usable), while `https://fireworks.ai/models/fireworks/whisper-v3` and `.../whisper-v3-turbo` return 404, and no docs page describes an endpoint or model ID for them.
- Auth for Fireworks (if the chat-audio route is ever used): `Authorization: Bearer $FIREWORKS_API_KEY`, base `https://api.fireworks.ai/inference/v1` ([OpenAI compatibility](https://docs.fireworks.ai/tools-sdks/openai-compatibility)).

### Recommendation
- **Exclude Fireworks from the STT provider list** (or show it as unsupported/"no dedicated transcription API"). Do not guess an endpoint from OpenAI compatibility; chat completions with `audio_url` is a different protocol, requires a dedicated GPU deployment, and returns model prose rather than a transcript.
- If a Fireworks adapter is ever requested, implement it as a separate `fireworks_chat_audio` research item and re-check the changelog for a shutdown notice first.

---

## 6. Together AI

**Confidence: High** on endpoint, multipart fields, limits, response schema and error shape; **Medium** on two documented conflicts (language default; non-Whisper serverless model IDs).

### Endpoint and auth
- `POST https://api.together.ai/v1/audio/transcriptions` (and `/v1/audio/translations`); base `https://api.together.ai/v1` ([overview](https://docs.together.ai/docs/inference/transcription/overview), [API reference](https://docs.together.ai/reference/audio-transcriptions), [OpenAPI](https://docs.together.ai/openapi.yaml)).
- Auth: `Authorization: Bearer $TOGETHER_API_KEY`.
- OpenAPI path `/v1/audio/transcriptions` accepts `multipart/form-data` only ([OpenAPI](https://docs.together.ai/openapi.yaml)).

### Request fields (multipart)
From [API reference](https://docs.together.ai/reference/audio-transcriptions) / [OpenAPI `AudioTranscriptionRequest`](https://docs.together.ai/openapi.yaml):

| Field | Required | Notes |
|---|---|---|
| `file` | yes | Binary upload **or** public HTTP/HTTPS URL string. Formats: `.wav`, `.mp3`, `.m4a`, `.webm`, `.flac`, `.ogg`, `.opus`, `.aac`. **Place `model` form field before `file`** so the server can dispatch without buffering the audio. |
| `model` | no | API reference enum lists only `openai/whisper-large-v3`; default `openai/whisper-large-v3`. Overview separately lists NVIDIA Parakeet/Nemotron and dedicated Deepgram models (see §6.2). |
| `language` | no | Optional ISO 639-1 code; `"auto"` = auto-detect; **OpenAPI default is `en`** (see conflict below). |
| `prompt` | no | Whisper-family only; other models accept the field for compatibility and ignore it. |
| `response_format` | no | `json` (default) or `verbose_json`. |
| `temperature` | no | 0.0–1.0, default `0`. |
| `timestamp_granularities` | no | `segment`/`word` or array; default `segment`; only used with `verbose_json`. |
| `timestamp_granularities[]` | no | Same values; alternate array form. |
| `diarize` | no | Boolean (default `false`); word-level `speaker_id` plus `speaker_segments[]`. Examples also pass `diarize="true"` as a string; schema is boolean. |
| `min_speakers`, `max_speakers` | no | Integer hints for diarization. |

### Models
- **Documented default: `openai/whisper-large-v3`** (API reference enum + default).
- Overview table also lists serverless `nvidia/parakeet-tdt-0.6b-v3`, `nvidia/nemotron-3-asr-streaming-0.6b`, `nvidia/nemotron-3.5-asr-streaming-0.6b`, and dedicated-only `deepgram/nova-3-en`, `deepgram/nova-3-multi`, `deepgram/flux` ([overview](https://docs.together.ai/docs/inference/transcription/overview)).
- **Conflict (Medium):** the OpenAPI/API-reference `model` enum lists only `openai/whisper-large-v3`, while the overview advertises the NVIDIA/Deepgram IDs. Treat `openai/whisper-large-v3` as the safe default; if exposing other model IDs, verify on a live call first (they may require dedicated endpoints or not be accepted on the serverless route).
- Good default for Hex: `openai/whisper-large-v3` (documented, prompt-capable, verbose timestamps).

### Limits
- Max request size (direct upload): **80 MB** → HTTP 413, error type `request_too_large` (features table) / `file_too_large` is the URL-fetch one; OpenAPI says 413 body is `text/html`.
- Max file size (URL fetch): **1 GB**; over → `400 file_too_large`.
- Max duration: **4 hours** per request; over → `400 audio_too_long`.
- Supported formats: `.wav`, `.mp3`, `.m4a`, `.webm`, `.flac`, `.ogg`, `.opus`, `.aac`.
- Sub-4-hour audio longer than upload cap should be sent as a public HTTPS URL in `file`.

### Language semantics
- ISO 639-1 for `language`; `"auto"` means auto-detect ([overview §Language support](https://docs.together.ai/docs/inference/transcription/overview)).
- **Conflict (Medium):** OpenAPI declares `default: en`, while the overview lists `"auto"` as "Auto-detect (default)". Implementation: **always send `language` explicitly** (`"auto"` for auto-detect) rather than relying on omission.
- `prompt`: Whisper-family only; ignored by Parakeet and other non-Whisper models.

### Response shape (exact paths)
OpenAPI `AudioTranscriptionResponse` = one of:

1. `AudioTranscriptionJsonResponse` (`response_format=json`): `{ "text": string }` required only. (Batch example also shows `duration`, `language`, `text`, but the non-batch schema only guarantees `text`.)
2. `AudioTranscriptionVerboseJsonResponse` (`response_format=verbose_json`):
   - `text` (string, required)
   - `language` (string, required; example `english` in schema, features example shows `en` — treat as opaque string)
   - `duration` (number, required; seconds)
   - `segments` (array, required): `{id:int, start:number, end:number, text:string}`
   - `words` (optional; only with `word` granularity): `{word, start, end, speaker_id?}`
   - `speaker_segments` (optional; only with `diarize`): `{speaker_id, start, end, words:[...], text, id}`

([OpenAPI](https://docs.together.ai/openapi.yaml), [API reference](https://docs.together.ai/reference/audio-transcriptions), [features](https://docs.together.ai/docs/inference/transcription/features).)

### Errors
- Envelope: `{"error": {"message": string, "type": string, "param": string|null, "code": string|null}}` (`ErrorData` in [OpenAPI](https://docs.together.ai/openapi.yaml); [API reference](https://docs.together.ai/reference/audio-transcriptions)).
- Statuses/codes: `400` with `audio_too_long`, `file_too_large`, `unsupported_format`, `invalid_params`; `401`; `413` direct upload too large (docs table says `request_too_large`; OpenAPI says `text/html` body); `429` rate limit; `500 processing_failed`; `503` temporarily unavailable ([features §Errors and troubleshooting](https://docs.together.ai/docs/inference/transcription/features)).
- 413 response body may be HTML, so don't assume JSON on 413.

### Gotchas
- Base host is `api.together.ai` (current docs); older examples elsewhere used `api.together.xyz` — use `api.together.ai`.
- Put `model` **before** `file` in multipart.
- `file` accepts a URL string; URL audio allows 1 GB / 4 h vs 80 MB upload cap.
- Explicitly send `language` (default conflict).
- `diarize` is a string in some examples and bool in schema; send `true`/`false` form field; parse response `speaker_segments` only when requested.

---

## 7. OpenRouter

**Confidence: High** on endpoint, both encodings, limits, response and error shapes, and catalog; **Medium** on per-provider `verbose_json` differences (OpenRouter explicitly says fields vary by provider).

### Endpoint and auth
- `POST https://openrouter.ai/api/v1/audio/transcriptions` (dedicated STT endpoint; JSON or OpenAI-compatible multipart) ([STT guide](https://openrouter.ai/docs/guides/overview/multimodal/stt), [API overview](https://openrouter.ai/docs/api-reference/overview)).
- Auth: `Authorization: Bearer $OPENROUTER_API_KEY` (same key as chat/responses).
- Base URL for OpenAI SDKs: `https://openrouter.ai/api/v1`.
- EU in-region base exists (`https://eu.openrouter.ai`) for Business; current model guides state `openai/gpt-transcribe`, `openai/whisper-large-v3`, and `x-ai/grok-stt-2.0` are **not** available via EU in-region routing ([gpt-transcribe guide](https://openrouter.ai/openai/gpt-transcribe/llms.txt), [whisper-large-v3 guide](https://openrouter.ai/openai/whisper-large-v3/llms.txt)). Do not assume EU parity.

### Encoding A — JSON with base64 `input_audio` (native OpenRouter shape)
From [STT guide](https://openrouter.ai/docs/guides/overview/multimodal/stt):

```json
{
  "model": "openai/whisper-1",
  "input_audio": { "data": "<base64 raw bytes, NOT a data URI>", "format": "wav" },
  "language": "en",
  "prompt": "...",
  "response_format": "verbose_json",
  "timestamp_granularities": ["word"]
}
```
Fields:
- `model` (required): e.g. `openai/whisper-1`.
- `input_audio` (required for JSON): `{ "data": base64 string, "format": "wav"|"mp3"|"flac"|"m4a"|"ogg"|"webm"|"aac" }`; per-model guides also document `{ "url": "https://...", "format": "mp3" }` for provider-fetched URLs where supported.
- `language` optional ISO-639-1; auto-detected if omitted.
- `prompt` optional context (forwarded only to supported providers; see table below).
- `temperature` optional 0–1.
- `response_format` optional: `json` (default) or `verbose_json`. **`text`, `srt`, `vtt` are rejected with 400.**
- `timestamp_granularities`: `["segment"]` and/or `["word"]`; only with `verbose_json`.
- `provider` optional routing object (`order`, `only`, `ignore`, `zdr`, `data_collection`, `options`).
- `diarize` optional boolean; requires `verbose_json`; adds word timestamps automatically and `speaker` labels; only some providers; unsupported model → 400.
- `keyterms` optional string[]; only some providers; unsupported → 400.
- `user`, `session_id`, `trace` optional observability fields.

### Encoding B — OpenAI-compatible multipart
- Point an OpenAI SDK at `baseURL: "https://openrouter.ai/api/v1"` or send `curl -F file=@audio.wav -F model=openai/whisper-large-v3` ([STT guide §OpenAI-Compatible Multipart Requests](https://openrouter.ai/docs/guides/overview/multimodal/stt)).
- Supported fields: `file`, `model`, `language`, `prompt`, `temperature`, `response_format`, `timestamp_granularities`, `diarize`, `keyterms[]`, `user`, `session_id`, `trace`; `source_url` may replace `file` on providers that support it (exactly one of `file`/`source_url`). `keyterms[]` repeated once per term (a JSON array in one part is treated as one literal term). `trace` is one text part holding a JSON-encoded object. Only `json`/`verbose_json`; `text`/`srt`/`vtt` → 400.
- **Multipart upload cap: 25 MB** (same as OpenAI). Base64 JSON past 25 MB is accepted **only for OpenAI and Groq models** (offloaded through a Durable Object); on other providers base64 JSON past the multipart cap is rejected. Use `input_audio.url` / `source_url` where supported, or mp3/opus to fit long recordings under 25 MB.
- Upstream providers time out after **60 seconds per request**; split long recordings.

### Models (live catalog, 2026-12-21)
`GET https://openrouter.ai/api/v1/audio/transcriptions/models` returned 40 models (live, subject to change); `GET /api/v1/models?output_modalities=transcription` is the discovery alternative ([catalog](https://openrouter.ai/api/v1/audio/transcriptions/models), [collection guide](https://openrouter.ai/collections/speech-to-text-models/llms.txt)). Notable IDs:
- OpenAI: `openai/gpt-transcribe`, `openai/whisper-large-v3`, `openai/whisper-large-v3-turbo`, `openai/whisper-1`, `openai/gpt-4o-transcribe`, `openai/gpt-4o-mini-transcribe`.
- xAI: `x-ai/grok-stt-2.0`.
- Mistral: `mistralai/voxtral-mini-transcribe-3-0`, `mistralai/voxtral-small-transcribe-3-0`, `mistralai/voxtral-mini-transcribe`.
- Microsoft: `microsoft/mai-transcribe-2.5`, `microsoft/mai-transcribe-2`, `microsoft/mai-transcribe-1.5`, `microsoft/azure-llm-speech`.
- ElevenLabs: `elevenlabs/scribe-v3`, `elevenlabs/scribe-v2`, `elevenlabs/scribe-v2-medical`.
- Others: `deepgram/nova-3`, `assemblyai/universal-3-6-pro`, `assemblyai/universal-3-5-pro`, `google/gemini-3.5-transcribe`, `google/chirp-3`, `qwen/qwen-audio-3.1-asr-flash`, `qwen/qwen-audio-3.1-asr-flash-filetrans`, `qwen/qwen3-asr-1.7b`, `qwen/qwen3-asr-0.6b`, `nvidia/nemotron-3.5-transcribe`, `nvidia/parakeet-tdt-0.6b-v3`, `nvidia/nemotron-3.5-asr-streaming-multilingual-0.6b`, `cohere/transcribe-2`, `cohere/transcribe-2-nano`, `meta/muse-voice-transcribe-1.0`, `stepfun/stepaudio-3-asr-max`, `fish-audio/transcribe-1`, `fish-audio/transcribe-1-pro`, `moondream/parakeet-ultra`.

**Good default:** `openai/gpt-transcribe` for best quality/current OpenAI model (`$0.000075`/s via OpenRouter; JSON + keyterms only, no verbose timestamps on OpenRouter per catalog); `openai/whisper-large-v3` or `openai/whisper-large-v3-turbo` for cost/timestamps (catalog: `$0.000008`–`$0.000031`/s depending on upstream; supports `verbose_json` + word/segment granularity) ([gpt-transcribe guide](https://openrouter.ai/openai/gpt-transcribe/llms.txt), [whisper-large-v3 guide](https://openrouter.ai/openai/whisper-large-v3/llms.txt), [catalog](https://openrouter.ai/api/v1/audio/transcriptions/models)).

### Response shape
- Base response: `{"text": "...", "usage": {"seconds": 9.2, "total_tokens": 113, "input_tokens": 83, "output_tokens": 30, "cost": 0.000508}}` ([STT guide §Response Format](https://openrouter.ai/docs/guides/overview/multimodal/stt)).
- `verbose_json` adds, per provider: `task` (`transcribe`, only when provider reports), `language`, `duration`, `confidence` (0–1, when provider scores whole transcript), `segments[]` (`start`, `end`, `text`, optional `speaker`), `words[]` (`word`, `start`, `end`, optional `speaker`, optional `confidence`; only when `"word"` in `timestamp_granularities[]`). Which fields appear **varies by provider**.
- Header: `X-Generation-Id` for tracking.
- Cost is in USD in `usage.cost`.

### Errors
- Envelope: `{"error": {"code": number, "message": string, "metadata"?: object}}`; HTTP status equals `error.code` for request errors ([errors and debugging](https://openrouter.ai/docs/api_reference/errors-and-debugging)).
- Relevant statuses documented in SDK error tables: 400, 401, 402, 403, 404, 408, 413, 422, 429, 500, 502, 503, 524, 529.
- STT-specific 400s: unsupported `response_format` (`text`/`srt`/`vtt`), `verbose_json` on a model/provider that doesn't return structured output (e.g. `openai/gpt-4o-transcribe`, `microsoft/mai-transcribe-1.5`), `diarize` on a non-diarizing model, `keyterms` on a non-keyterm model, base64 JSON above 25 MB on non-OpenAI/Groq models.
- "Model not found" → check the slug (`openai/whisper-1`, not `whisper-1`); use the models API.

### Gotchas
- OpenRouter is **not** "no STT" as of Dec 2026 — dedicated STT exists; it is a gateway over many providers, so behavior (timestamps, diarization, keyterms, errors) varies by selected model/provider.
- `input_audio.data` is raw base64 **without** a `data:` prefix; `format` is required.
- 25 MB is the multipart cap; base64 JSON >25 MB only works for OpenAI/Groq-backed models; 60 s upstream timeout means long uploads should be split.
- `response_format` is only `json` or `verbose_json`; no `text`/`srt`/`vtt`.
- `language` auto-detected if omitted; `prompt` is not forwarded to all providers (OpenAI/Azure/Groq/Together forward it; Alibaba maps to system; AssemblyAI conditionally; others ignore). Use `keyterms` for boosting where supported.

---

## 8. Generic OpenAI-compatible transcription endpoints

**Confidence: High** for the shared wire contract and the two cited self-hosted implementations; **Medium** for how strictly third-party "OpenAI-compatible" servers follow it.

### De-facto contract (lowest common denominator)
Use this for a user-configured `custom_openai_compatible` provider:

```
POST {base_url}/audio/transcriptions
Authorization: Bearer {api_key}
Content-Type: multipart/form-data; boundary=...

file=<audio bytes; filename with extension; content-type audio/wav|audio/mpeg|...>
model=<model id>
language=<ISO-639-1>            (optional; omit for auto where supported)
prompt=<context>                (optional)
response_format=json            (safest; fall back to text only if configured)
temperature=0                   (optional)
```
- Read transcript from `.text` (JSON) or raw body if the server returns text.
- Treat `language`, `prompt`, `response_format`, `temperature`, `timestamp_granularities[]` as **capability-probed**: many compatible servers ignore unknown fields, some reject them; start with `file` + `model` only, then add optional fields.
- Do not assume `verbose_json`/word timestamps exist: OpenAI's current `gpt-transcribe` doesn't return them, Groq/Together/OpenRouter vary, Mistral forbids `word`, xAI doesn't use the OpenAI shape at all.
- Base path can differ: Groq uses `/openai/v1`, Fireworks-chat uses `/inference/v1`, OpenRouter uses `/api/v1`, self-hosted often `/v1`. Make `base_url` and optional `path` configurable; default to appending `/audio/transcriptions`.

### Documented implementations
- **Speaches** (OpenAI-compatible local server): exposes `/v1/audio/transcriptions` and is documented as compatible with the OpenAI SDKs / OpenAI speech-to-text API ([Speaches speech-to-text docs](https://speaches.ai/usage/speech-to-text/)).
- **whisper.cpp server**: separate `/inference` endpoint (default `127.0.0.1:8080`, multipart fields `file`, `temperature`, `temperature_inc`, `prompt`, `carry_initial_prompt`, `response_format=json`); its README does **not** advertise `/v1/audio/transcriptions`, so it is **not** a drop-in OpenAI path without a proxy ([whisper.cpp server README](https://github.com/ggml-org/whisper.cpp/blob/master/examples/server/README.md)).
- **OpenRouter multipart** and **Mistral's OpenAI SDK compatibility layer** are the two hosted providers that explicitly accept OpenAI-shaped multipart requests ([OpenRouter STT guide](https://openrouter.ai/docs/guides/overview/multimodal/stt), [Mistral deprecated docs](https://docs.mistral.ai/studio/audio/deprecated/speech-to-text/offline-transcription)).

### Adapter recommendation for custom endpoints
Keep the custom adapter strictly OpenAI-multipart; expose config for base URL, path, auth header name/value, model, optional `language`/`prompt`, and `response_format`. Normalize only `.text` (plus optional `.language`, `.duration`, `.segments[]`, `.words[]`) and surface the raw JSON on parse failure so users can debug non-conforming servers.

---

## 9. Cross-provider gotchas and documentation gaps

1. **xAI premise:** dedicated STT exists (`POST https://api.grok.com/v1/stt`, `grok-voice-transcribe-2.0`); the old "no dedicated STT" assumption is stale. But xAI is **not** OpenAI-compatible: no `response_format`, `file` must be last, response has `words`/`duration`/`language` but no `segments`/`usage`, and `keyterm` (not `prompt`/`keywords`) is the vocabulary field.
2. **Mistral is OpenAI-request-compatible but not OpenAI-response-compatible:** multipart `file`+`model` works like OpenAI; response uses `segments[].text/start/end/speaker_id`, `usage.prompt_audio_seconds`, and `language:null` unless `return_language`; errors use `{object:"error",message,type,param,code,raw_status_code}`, with 401 `{detail:"Invalid API Key"}` and 422 `{detail:[...]}`.
3. **OpenRouter is a gateway:** the same request may hit OpenAI, Groq, Together, Mistral, Deepgram, etc. `verbose_json`, `diarize`, `keyterms`, and prompt forwarding vary by provider; 400s are documented for unsupported feature/model combinations. 25 MB multipart cap; base64 >25 MB only for OpenAI/Groq models; 60 s upstream timeout.
4. **Model-ID churn:** OpenAI retires the legacy transcription models and `/v1/audio/translations` on **2027-02-26** (§1); xAI retires `grok-voice-transcribe-1.0` (2026-10-02); Groq retired `distil-whisper-large-v3-en` (2025-08-23); Mistral moved to Voxtral 3 IDs. Keep model IDs in config and validate/resolve via each provider's `/models` or discovery endpoint where available.
5. **Language parameter differs:** OpenAI `gpt-transcribe` uses `languages[]` (array, ISO 639-1/selected 639-3/zh locales); Groq/Together/OpenRouter use `language` (ISO 639-1; Together/OpenRouter support `auto`); Mistral requires two-letter ISO 639-1 and 422s otherwise; xAI uses optional BCP-47-ish `language` and returns BCP-47 `language`.
6. **Audio limits are wildly different:** OpenAI 25 MB; Groq 25 MB free / 100 MB dev (model page says 100 MB); Together 80 MB / 1 GB URL / 4 h; xAI 500 MB; Mistral undocumented for Voxtral 3 (context window 65,536 tokens shared with `context_bias`); OpenRouter 25 MB multipart (base64 exceptions) + 60 s upstream; Fireworks N/A.
7. **Error envelopes vary:** OpenAI/Groq/Together/OpenRouter use `{"error":{...}}` with different extra fields; Mistral uses flat `{object:"error",...}` with 401/422 exceptions; xAI error body not documented on the STT page (handle generic JSON/text).
8. **Empty transcript:** Mistral explicitly says empty `text` can mean no speech or unreadable format; other providers may return `text:""`. Treat empty text as a valid result, not necessarily an error.
9. **Don't map "audio in chat" to transcription:** Fireworks has only chat-completions `audio_url` (Qwen3 Omni, dedicated deployment) and returns prose; xAI's audio-in-chat alternative is realtime speech-to-speech, not a file transcript. Keep these out of the STT adapter family.

---

## 10. Adapter design notes (detailed matrix)

| Family | Providers | Endpoint pattern | Transport | Auth | Response normalization | Confidence / notes |
|---|---|---|---|---|---|---|
| **A. OpenAI multipart transcription** | OpenAI, Groq, Together, OpenRouter (multipart mode), Mistral (request-compatible), custom OpenAI-compatible | `POST {base}/audio/transcriptions` (Groq: `https://api.groq.com/openai/v1`; Together: `https://api.together.ai/v1`; OpenAI: `https://api.openai.com/v1`; OpenRouter: `https://openrouter.ai/api/v1`; Mistral: `https://api.mistral.ai/v1`) | `multipart/form-data`: `file`, `model`, optional `language`/`prompt`/`response_format`/`temperature`/`timestamp_granularities[]` | `Authorization: Bearer <key>` | `text`; optional `language`, `duration`, `segments[]`, `words[]` | **High.** One client + per-provider capability flags. Watch: OpenAI `gpt-transcribe` uses `languages[]` not `language` and only `json`; Groq `file` or `url`; Together `model` before `file`; Mistral `context_bias`/`diarize`/`segment` only; OpenRouter only `json`/`verbose_json`. |
| **B. xAI native STT multipart** | xAI / SpaceXSI | `POST https://api.grok.com/v1/stt` (streaming `wss://api.grok.com/v1/stt`) | `multipart/form-data`: options first, **`file` last**; `model`, optional `language`, `format`, `keyterm[]`, `diarize`, `filler_words`, `vad_threshold`, `redact[]`, `multichannel`, `channels`, `audio_format`, `sample_rate` | `Authorization: Bearer $XAI_API_KEY` | `text`, `language` (BCP-47), `duration`, `words[{text,start,end,speaker?,redacted_text?}]`, optional `channels[]` | **High.** Separate adapter; not OpenAI-compatible (no `response_format`/`segments`/`usage`; `keyterm` instead of `prompt`). 500 MB cap. |
| **C. OpenRouter JSON STT** | OpenRouter | `POST https://openrouter.ai/api/v1/audio/transcriptions` | `application/json`: `model`, `input_audio:{data(base64 raw),format}` (or `url`), optional `language`/`prompt`/`temperature`/`response_format`/`timestamp_granularities`/`provider`/`diarize`/`keyterms` | `Authorization: Bearer $OPENROUTER_API_KEY` | `text`; `usage{seconds,total_tokens,input_tokens,output_tokens,cost}`; verbose adds provider-dependent `language`/`duration`/`segments[]`/`words[]` | **High.** Choose when base64 avoids multipart or when you need gateway routing; no 25 MB multipart cap for OpenAI/Groq backed models (but 60 s upstream timeout). |
| **D. Mistral multipart (OpenAI-request-compatible, native response/error)** | Mistral | `POST https://api.mistral.ai/v1/audio/transcriptions` | multipart: `model` (`voxtral-mini-transcribe-3` / `-3-0`), one of `file`/`file_url`/`file_id`, optional `language` (2-letter), `timestamp_granularities=segment`, `diarize`, `context_bias[]`, `speaker_references`, `temperature`, `return_language` | `Authorization: Bearer $MISTRAL_API_KEY` | `text`, `model`, `language` (often `null`), `segments[{type,text,start,end,speaker_id}]`, `usage{prompt_audio_seconds,...}`, `finish_reason` | **High** on shape; **Medium** on `return_language`, formats/duration limits (docs gap). Can reuse Family A transport with custom field/response/error mapping. |
| **E. OpenAI-compatible custom / self-hosted** | User-configured base URL; Speaches; clones | `POST {base}/audio/transcriptions` (configurable path) | multipart: `file`, `model`, optional `language`, `prompt`, `response_format=json` | configurable header (`Authorization: Bearer` default) | `.text` required; optional `language`, `duration`, `segments`, `words`; raw body fallback | **Medium.** Capability-probe optional fields; don't assume `verbose_json` or timestamps. whisper.cpp server uses `/inference`, not this path. |
| **F. Fireworks (unsupported for STT)** | Fireworks | none documented (chat audio only: `POST https://api.fireworks.ai/inference/v1/chat/completions` with `audio_url`, dedicated Qwen3 Omni) | JSON chat | `Authorization: Bearer $FIREWORKS_API_KEY` | chat text `choices[0].message.content` | **High** that no dedicated STT exists; **Medium** on old audio-inference shutdown date (deprecated 2026-06-10, no date published). Exclude from transcription providers. |

### Suggested internal adapter split
- `OpenAiMultipartStt` (Family A): configurable base URL/auth/model + provider quirks:
  - OpenAI: `model="gpt-transcribe"`, language field name `languages[]`, `response_format` omitted or `json`; no timestamps.
  - Groq: base `https://api.groq.com/openai/v1`; `response_format` optional `json`/`text`/`verbose_json`.
  - Together: base `https://api.together.ai/v1`; `model` part first; explicit `language` (`auto` or code).
  - OpenRouter multipart: base `https://openrouter.ai/api/v1`; only `json`/`verbose_json`; 25 MB; treat `verbose_json` fields as optional.
  - Custom: minimal fields + tolerant parser.
- `MistralStt` (Family D): multipart + custom fields (`context_bias[]`, `diarize`, `timestamp_granularities=segment`, `return_language`) + native response/error parser. Can share multipart code with A but not response/error mapping.
- `XaiStt` (Family B): multipart with mandatory `file` last; always JSON with `words`; parse `text`/`language`/`duration`/`words`; map status 400/401/413/429/502/503.
- `OpenRouterJsonStt` (Family C): optional second transport for OpenRouter; JSON base64 `input_audio`; parse `text` + `usage`; verbose optional by model.
- `OpenAiCompatibleCustomStt` (Family E): Family A minimal with probing.
- Fireworks: no STT adapter.

---

## Sources (fetched 2026-12-21)

**OpenAI**
- [Speech-to-text / File transcription guide](https://developers.openai.com/api/docs/guides/speech-to-text.md)
- [Create transcription API reference](https://developers.openai.com/api/reference/resources/audio/subresources/transcriptions/methods/create.md)
- [GPT-Transcribe model page](https://developers.openai.com/api/docs/models/gpt-transcribe.md)
- [Deprecations](https://developers.openai.com/api/docs/deprecations.md)
- [Error codes](https://developers.openai.com/api/docs/guides/error-codes.md)
- [API overview (auth/base URL)](https://developers.openai.com/api/reference/overview.md)
- [OpenAI OpenAPI spec (`Error`/`ErrorResponse`)](https://raw.githubusercontent.com/openai/openai-openapi/master/openapi.yaml)

**Groq**
- [Speech to Text](https://console.groq.com/docs/speech-to-text)
- [API Reference — Audio](https://console.groq.com/docs/api-reference#audio-transcription)
- [API Error Codes and Responses](https://console.groq.com/docs/errors)
- [OpenAI Compatibility](https://console.groq.com/docs/openai)
- [Deprecations](https://console.groq.com/docs/deprecations)
- [Whisper Large V3 Turbo model page](https://console.groq.com/docs/model/whisper-large-v3-turbo)
- [Whisper Large V3 model page](https://console.groq.com/docs/model/whisper-large-v3)
- [groq-python `Transcription` type](https://github.com/groq/groq-python/blob/main/src/groq/types/audio/transcription.py)

**Mistral**
- [Speech to Text overview](https://docs.mistral.ai/studio/audio/speech-to-text)
- [File transcription](https://docs.mistral.ai/studio/audio/speech-to-text/transcribe-files)
- [Audio Transcriptions API reference](https://docs.mistral.ai/api/endpoint/audio/transcriptions)
- [Limits](https://docs.mistral.ai/studio/audio/specs-and-limits/limits)
- [Audio formats](https://docs.mistral.ai/studio/audio/specs-and-limits/audio-formats)
- [Languages](https://docs.mistral.ai/studio/audio/specs-and-limits/languages)
- [Migrate from Voxtral 2](https://docs.mistral.ai/studio/audio/migrate-from-voxtral-2)
- [Context bias](https://docs.mistral.ai/studio/audio/speech-to-text/bias-context-and-vocabulary)
- [Error glossary](https://docs.mistral.ai/resources/error-glossary)
- [Troubleshoot audio and OCR](https://docs.mistral.ai/resources/troubleshoot/studio-audio-ocr)
- [Deprecated offline transcription (OpenAI SDK compatibility, old limits/auth)](https://docs.mistral.ai/studio/audio/deprecated/speech-to-text/offline-transcription)

**xAI / SpaceXSI**
- [Speech to Text](https://docs.grok.com/developers/model-capabilities/audio/speech-to-text)
- [REST API reference — Voice / Speech to text](https://docs.grok.com/developers/rest-api-reference/inference/voice#speech-to-text---rest)
- [Voice overview](https://docs.grok.com/developers/model-capabilities/audio/voice)
- [Quickstart](https://docs.grok.com/developers/quickstart)
- [Debugging errors](https://docs.grok.com/developers/debugging)
- [Release notes](https://docs.grok.com/developers/release-notes)

**Fireworks**
- [Changelog — 2026-06-10 audio inference deprecation](https://docs.fireworks.ai/updates/changelog#2026-06-10)
- [Video & audio inputs](https://docs.fireworks.ai/guides/video-audio-inputs)
- [OpenAI compatibility](https://docs.fireworks.ai/tools-sdks/openai-compatibility)
- [Docs sitemap](https://docs.fireworks.ai/sitemap.xml)
- [Docs search](https://docs.fireworks.ai/.well-known/search?q=audio+transcription)

**Together**
- [Transcribe audio](https://docs.together.ai/docs/inference/transcription/overview)
- [Advanced transcription options](https://docs.together.ai/docs/inference/transcription/features)
- [Create a transcription API reference](https://docs.together.ai/reference/audio-transcriptions)
- [Together OpenAPI spec](https://docs.together.ai/openapi.yaml)

**OpenRouter**
- [Speech-to-Text guide](https://openrouter.ai/docs/guides/overview/multimodal/stt)
- [API overview](https://openrouter.ai/docs/api-reference/overview)
- [Errors and Debugging](https://openrouter.ai/docs/api_reference/errors-and-debugging)
- [STT models catalog](https://openrouter.ai/api/v1/audio/transcriptions/models)
- [STT collection guide](https://openrouter.ai/collections/speech-to-text-models/llms.txt)
- [OpenAI GPT Transcribe on OpenRouter](https://openrouter.ai/openai/gpt-transcribe/llms.txt)
- [OpenAI Whisper Large V3 on OpenRouter](https://openrouter.ai/openai/whisper-large-v3/llms.txt)
- [xAI Grok STT 2.0 on OpenRouter](https://openrouter.ai/x-ai/grok-stt-2.0/llms.txt)

**Generic / self-hosted**
- [Speaches speech-to-text docs](https://speaches.ai/usage/speech-to-text/)
- [whisper.cpp server README](https://github.com/ggml-org/whisper.cpp/blob/master/examples/server/README.md)

---

## 11. Recommended adapter families (concise, grouped by protocol)

| Protocol family | Providers | Wire contract in one line | Build as |
|---|---|---|---|
| **OpenAI-compatible multipart transcription** | OpenAI, Groq, Together, OpenRouter (multipart mode), custom/self-hosted (e.g. Speaches); Mistral is request-compatible but needs native response/error mapping | `POST {base}/audio/transcriptions`, `Authorization: Bearer <key>`, `multipart/form-data` with `file` + `model` (+ optional `language`/`prompt`/`response_format`); read `text` | `OpenAiMultipartStt` with per-provider quirks (OpenAI `languages[]`+`json`; Groq `/openai/v1`; Together `model` first + explicit `language`; OpenRouter only `json`/`verbose_json`; custom probes optional fields) |
| **Mistral multipart (OpenAI-request-shaped, native response/errors)** | Mistral only | Same endpoint shape and multipart `file`+`model`, but native fields (`context_bias[]`, `diarize`, `timestamp_granularities=segment`, `file_url`/`file_id`, `return_language`), native response (`segments[].text/start/end/speaker_id`, `usage.prompt_audio_seconds`) and native errors | `MistralStt` (may share multipart writer with the OpenAI family; separate field/response/error layer) |
| **OpenRouter JSON base64 STT** | OpenRouter only | `POST https://openrouter.ai/api/v1/audio/transcriptions`, `Authorization: Bearer <key>`, `application/json` with `model` + `input_audio:{data(base64 raw),format}`; read `text` + `usage` | `OpenRouterJsonStt` (optional second transport; 60 s upstream timeout; 25 MB multipart cap only applies to the multipart mode) |
| **xAI native multipart STT** | xAI / SpaceXSI only | `POST https://api.grok.com/v1/stt`, `Authorization: Bearer $XAI_API_KEY`, multipart with options first and **`file` last**; response `text`, `language` (BCP-47), `duration`, `words[]`, optional `channels[]` | `XaiStt` (separate adapter; no `response_format`/`segments`/`usage`, `keyterm` not `prompt`, 500 MB cap) |
| **No transcription protocol** | Fireworks | No documented STT endpoint; only chat-completions `audio_url` (Qwen3 Omni, dedicated deployment) returning prose; old audio inference deprecated 2026-06-10 | Do not build an STT adapter; exclude or mark unsupported |
