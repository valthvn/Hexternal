# Cloud STT provider APIs — Group B

**Providers:** Google Gemini API (`generativelanguage`, AI Studio), Deepgram, AssemblyAI, ElevenLabs; brief coverage of Speechmatics, Soniox, Cartesia, and Rev AI.

**Research date:** 2026-12-21. All facts below were fetched from the providers' official documentation on that date (URLs in §11). Provider APIs in this space changed substantially during 2026 (AssemblyAI's default model changed 2026-11-17; Gemini Transcribe 1 shipped in December 2026; Soniox v6 shipped 2026-11-03; ElevenLabs Scribe v3 is current but model tables are stale), so **re-verify model IDs and defaults before merging client code** and prefer probing `/models`-style endpoints where available.

**Target workload:** synchronous/batch transcription of a short (5–60 s) mono WAV clip from a desktop app, plus optional prompt/vocabulary, language hint, and word timings. Sections are written so an HTTP client can be implemented directly from them.

**Confidence legend used throughout:**

| Mark | Meaning |
| --- | --- |
| ✅ | Directly stated in official docs fetched for this report. |
| ⚠️ | Docs conflict, or the fact is an inference from an official code sample/schema; the caveat is stated inline. |
| ❓ | Not documented in the pages fetched; treat as unknown and probe before relying on it. |

---

## 1. Google Gemini API (`generativelanguage.googleapis.com` / AI Studio)

### 1.1 Documentation location and API surface

As of 2026-12-21 the Gemini API documentation has moved from `ai.google.dev/gemini-api/docs/...` (which now redirects to AI Studio) to **`https://aistudio.google.com/docs/...`**, with clean Markdown at `*.md` and an index at `https://aistudio.google.com/llms.txt` ([llms.txt](https://aistudio.google.com/llms.txt)). The REST base URL remains `https://generativelanguage.googleapis.com/` ([discovery v1beta](https://generativelanguage.googleapis.com/$discovery/rest?version=v1beta), [discovery v1](https://generativelanguage.googleapis.com/$discovery/rest?version=v1)).

Two API styles exist:

- **`generateContent`** — the legacy-but-supported REST surface (`POST /v1beta/models/{model}:generateContent`, also `/v1/...`). The dedicated transcription guide documents `generateContent` for `gemini-transcribe-1` (both page variants `transcribe.md` and `transcribe.md?generate-content=true` are published).
- **Interactions API** (`POST /v1beta/interactions`) — the docs' stated default for new SDK integrations. Not needed for a plain synchronous transcription: the transcription guide and all current Transcribe examples use `generateContent`. ([overview](https://aistudio.google.com/docs/transcribe.md?generate-content=true), [llms.txt](https://aistudio.google.com/llms.txt))

There is **also a dedicated speech-to-text model family** — do not reach for a general chat model when a deterministic transcript is wanted:

| Model ID | Status | Notes |
| --- | --- | --- |
| `gemini-transcribe-1` | Active, stable (latest update December 2026) | **Recommended default.** Purpose-built ASR: up to 8 h audio, 93 languages auto/code-switch, word timestamps, diarization (8 speakers ≤15 min), custom vocabulary (1,000 terms), `VERBATIM` / `SMART` modes. ([model page](https://aistudio.google.com/docs/models/gemini-transcribe-1.md)) |
| `gemini-3.5-transcribe` | Active, predecessor | Same request schema; drop-in replace with `gemini-transcribe-1`. ([migration note](https://aistudio.google.com/docs/models/gemini-transcribe-1.md)) |
| `gemini-transcribe-live-1` | Active, realtime | WebSocket/Live API only; not for batch. ([llms.txt](https://aistudio.google.com/llms.txt)) |
| `gemini-helium`, `gemini-4-carbon`, `gemini-4-neon`, `gemini-4-hydrogen`, `gemini-3.5-flash-lite` | Active general models | Every listed general model accepts audio; `gemini-helium` is the default general-purpose model. Transcript via prompt. ([latest models](https://aistudio.google.com/docs/latest-model.md), [audio understanding](https://aistudio.google.com/docs/audio.md?generate-content=true)) |

### 1.2 Synchronous transcription — dedicated Transcribe model

**Step 1 (local file): upload via Files API** — resumable upload; the docs do not show a simpler single-shot form. ([files guide](https://aistudio.google.com/docs/files.md?generate-content=true), [audio guide](https://aistudio.google.com/docs/audio.md?generate-content=true)):

```http
POST https://generativelanguage.googleapis.com/upload/v1beta/files
x-goog-api-key: $GEMINI_API_KEY
X-Goog-Upload-Protocol: resumable
X-Goog-Upload-Command: start
X-Goog-Upload-Header-Content-Length: <byte-count>
X-Goog-Upload-Header-Content-Type: audio/wav
Content-Type: application/json

{"file":{"display_name":"AUDIO"}}
```

Read the `x-goog-upload-url` response header, then:

```http
POST <x-goog-upload-url>
Content-Length: <byte-count>
X-Goog-Upload-Offset: 0
X-Goog-Upload-Command: upload, finalize
Content-Type: audio/wav

<raw audio bytes>
```

The finalize response is JSON with the file object; samples extract `jq ".file.uri"` (e.g. `https://generativelanguage.googleapis.com/v1beta/files/<id>`) and `.file.mimeType`. File URIs from `/v1/files/<id>` and `/v1beta/files/<id>` are interchangeable across `v1` and `v1beta`. Files live 48 h and cost nothing to store. ✅ ([files](https://aistudio.google.com/docs/files.md?generate-content=true))

**Step 2: generate the transcript** ([transcribe guide](https://aistudio.google.com/docs/transcribe.md?generate-content=true)):

```http
POST https://generativelanguage.googleapis.com/v1beta/models/gemini-transcribe-1:generateContent
x-goog-api-key: $GEMINI_API_KEY
Content-Type: application/json

{
  "contents": [{
    "parts": [{
      "fileData": {
        "fileUri": "https://generativelanguage.googleapis.com/v1beta/files/<id>",
        "mimeType": "audio/wav"
      }
    }]
  }],
  "generationConfig": {
    "audioTranscriptionConfig": {
      "languageCodes": ["en-US"],
      "customVocabulary": ["Hex", "Parakeet"],
      "wordTimestamp": true,
      "diarization": false,
      "mode": "VERBATIM"
    }
  }
}
```

No prompt/text part is required for `gemini-transcribe-1` in any of the documented examples. `generationConfig.audioTranscriptionConfig` is confirmed in the generatedContent API reference ([generateContent reference](https://aistudio.google.com/api-reference/generate-content.md?api-version=v1beta), `AudioTranscriptionConfig`) and the transcription guide.

**Simplest alternatives instead of the Files API:**

- **Inline base64** — put `{"inlineData":{"mimeType":"audio/wav","data":"<base64>"}}` in the `parts` array instead of `fileData` (the docs' REST examples also spell protobuf-JSON snake_case `inline_data`/`mime_type`; camelCase is what the newer REST examples and the API reference use — either is accepted JSON for proto3). Limit: **the audio guide states max request size 20 MB** including prompt/instructions/files; the newer file-input-methods table says **100 MB per request/payload (50 MB PDFs)** and the Files API guide says to use the Files API above 100 MB. ⚠️ Docs disagree (20 MB vs 100 MB); a 60 s 16 kHz 16-bit mono WAV is ~1.9 MB (+33% base64 ≈ 2.6 MB), so both limits are comfortably met for our target workload. Use Files API when total request size is anywhere near 15–20 MB. ([audio guide](https://aistudio.google.com/docs/audio.md?generate-content=true), [file input methods](https://aistudio.google.com/docs/file-input-methods.md?generate-content=true))
- **External HTTPS URL** — pass `fileData.fileUri` = a public or pre-signed URL (S3/Azure SAS-compatible), max **15 MB per file**, fetched per request; Gemini 2.0 family not supported. ([file input methods](https://aistudio.google.com/docs/file-input-methods.md?generate-content=true))
- **GCS registration** — `POST /v1beta/files:register` with `Authorization: Bearer <OAuth access token>` (not an API key) for `gs://` URIs, max 2 GB/file. Not relevant to desktop clips. ([file input methods](https://aistudio.google.com/docs/file-input-methods.md?generate-content=true))

### 1.3 Auth

- **API key:** `x-goog-api-key: <GEMINI_API_KEY>` on every REST call, including the `/upload/v1beta/files` step. ✅ ([transcribe REST examples](https://aistudio.google.com/docs/transcribe.md?generate-content=true))
- Bearer works only where OAuth/ADC is expected (GCS file registration returns `Authorization: Bearer ${access_token}`; Files API upload still shows `x-goog-api-key`). ✅ ([file input methods](https://aistudio.google.com/docs/file-input-methods.md?generate-content=true))
- OpenAI-compatible endpoint uses `Authorization: Bearer $GEMINI_API_KEY` (`base_url = https://generativelanguage.googleapis.com/v1beta/openai/`). ✅ ([OpenAI compatibility](https://aistudio.google.com/docs/openai.md))
- **Key-type gotcha:** since 2026-05-28 all newly created AI Studio keys are *authorization (auth) keys* (service-account-bound) and **unrestricted standard keys are rejected**; keys restricted to the Gemini API continue to work. New auth keys can take up to a minute to activate — an immediate `401 UNAUTHENTICATED` on a fresh key may be transient; wait ~1 min and retry. ✅ ([API keys](https://aistudio.google.com/docs/api-key.md))

### 1.4 Request encoding, formats, limits

- **JSON request body** (no multipart; audio is either a file URI or base64 string). ✅
- **`gemini-transcribe-1` supported MIME types:** `audio/wav`, `audio/mp3`, `audio/aiff`, `audio/aac`, `audio/ogg`, `audio/flac`, `audio/mpeg`, `audio/m4a`, `audio/l16` (or `audio/l16;rate=<Hz>`, `s16le` samples), `audio/opus`, `audio/webm`. Container-wrapped G.711 (A-law/µ-law inside WAV/AU) is supported via the container MIME type; raw headerless `audio/alaw` / `audio/mulaw` are **not** supported by the Transcribe model. ✅ ([transcribe formats](https://aistudio.google.com/docs/transcribe.md?generate-content=true))
- **General audio understanding models** additionally list `audio/alaw` and `audio/mulaw`; WAV/MP3/AIFF/AAC/OGG/FLAC/MPEG/M4A/L16/Opus/WebM are supported. ✅ ([audio](https://aistudio.google.com/docs/audio.md?generate-content=true))
- **Limits (`gemini-transcribe-1`):** audio up to **8 h** per request for transcription and word timestamps; **speaker diarization only up to 15 min / 8 speakers**; custom vocabulary **≤1,000 terms**; `sourceText` ≤64 KiB; input token limit 1,048,576, output limit 262,144; **no Batch API, Flex, Priority, thinking, caching, code execution, function calling, search grounding or Live API** for this model. ✅ ([model page](https://aistudio.google.com/docs/models/gemini-transcribe-1.md))
- **General models:** as of now, max audio per prompt 9.5 h; ~32 tokens/s of audio (1 min ≈ 1,920 tokens); audio is downsampled to 16 kbps; multi-channel input is mixed down to mono. ✅ ([audio](https://aistudio.google.com/docs/audio.md?generate-content=true))

### 1.5 Language semantics

- `audioTranscriptionConfig.languageCodes`: **BCP-47** codes (e.g. `["en-US"]`, `["es-ES"]`). Omit or pass `[]` for automatic detection; auto-detect handles code-switching and 93 languages (list on the transcribe guide, e.g. `en-US`, `en-GB`, `en-IN`, `es-419`, `cmn-Hans-CN`, `ja-JP`, `de-DE`, …). ✅ ([transcribe languages](https://aistudio.google.com/docs/transcribe.md?generate-content=true))
- Response per-part field is `languageCode` (e.g. `"en"`), populated automatically in `VERBATIM` mode; a `SMART`-mode result may also carry it. ⚠️ (guide says populated in VERBATIM; schema lists it as optional).

### 1.6 Prompt, context, vocabulary

- `customVocabulary: string[]` — up to **1,000** uncommon terms/acronyms/brand names/proper nouns. Works with diarization and timestamps. ✅
- `mode`: `"VERBATIM"` (default) or `"SMART"`. `SMART` removes disfluencies, resolves inline self-corrections, applies structured formatting, and enables **voice editing** (spoken edit/rewrite/format instructions; optional `sourceText`, ≤64 KiB). **`SMART` is incompatible with `wordTimestamp` and `diarization`.** ✅
- There is no free-form "prompt" field on the Transcribe model; the API reference's `AudioTranscriptionConfig` lists exactly `languageCodes`, `customVocabulary`, `wordTimestamp`, `diarization`, `sourceText`, `mode`. ✅ ([API reference](https://aistudio.google.com/api-reference/generate-content.md?api-version=v1beta))
- **General models** (audio understanding): use ordinary prompt text plus optional `systemInstruction`; for a plain transcript the documented prompt is `"Generate a transcript of the speech."`; structured JSON output via `generationConfig.responseMimeType: "application/json"` + `responseSchema` is demonstrated in the audio guide for segment/language/emotion extraction. ✅ ([audio](https://aistudio.google.com/docs/audio.md?generate-content=true))

### 1.7 Response shape

For `gemini-transcribe-1` (confirmed against the generatedContent API reference's `Part.audioTranscription` → `AudioTranscription`, plus the transcribe guide's REST example):

```json
{
  "candidates": [{
    "content": {
      "parts": [{
        "text": "Hello world",
        "audioTranscription": {
          "text": "Hello world",
          "speakerLabel": "spk:0",
          "languageCode": "en",
          "words": [
            {"word": "Hello", "startOffset": "0.100s", "endOffset": "0.400s"},
            {"word": "world", "startOffset": "0.500s", "endOffset": "0.800s"}
          ]
        }
      }],
      "role": "model"
    },
    "finishReason": "STOP"
  }]
}
```

- Transcript text: `candidates[0].content.parts[].audioTranscription.text` — **join across all parts with a space**; `part.text` is populated too, but the docs warn `response.text` concatenates diarized/code-switched turns **without** whitespace, so prefer joining `audioTranscription.text`. In SMART mode a voice edit can clear all text (`text`/`audio_transcription.text` may be unset/`None` — default to `""`). ✅
- Word timings: `words[].word`, `.startOffset`, `.endOffset` — **strings with unit suffix** like `"0.100s"` (parse as durations, not bare floats). Present only when `wordTimestamp: true`. ✅
- Diarization: `audioTranscription.speakerLabel` (e.g. `"spk:0"`/`"spk_1"` — the guide's example uses `spk:0`; schema description mentions `spk_1`), per part. ✅
- Language: `audioTranscription.languageCode`. ✅
- Token usage: `usageMetadata` (see generatedContent reference). ✅
- **General models** return the transcript in `candidates[0].content.parts[].text` (SDK `response.text`); no `audioTranscription` object. ✅
- **No `duration` field** is returned by `generateContent` for transcription. ❓ (compute duration locally from the WAV header; the API reference's candidate has no audio duration field.)

### 1.8 Errors, status codes, rate limits

- **Interactions API** error body (explicitly documented): `{"error":{"code":"invalid_request","message":"..."}}` with snake_case codes (`invalid_request`, `authentication`, `permission_denied`, `model_not_found`, `rate_limit_exceeded`, `quota_exceeded`, `too_many_requests`, `service_unavailable`, `deadline_exceeded`, …). ✅ ([API errors](https://aistudio.google.com/docs/api-errors.md))
- **`generateContent`** error body: the current docs do not show a verbatim `generateContent` error example. The REST surface follows Google's standard error envelope, `{"error":{"code":<int>,"message":"...","status":"<GRPC_CODE>","details":[...]}}`, with HTTP status mirroring `code` (e.g. `400 INVALID_ARGUMENT`, `401 UNAUTHENTICATED`, `403 PERMISSION_DENIED`, `404 NOT_FOUND`, `429 RESOURCE_EXHAUSTED`, `500 INTERNAL`, `503 UNAVAILABLE`). ⚠️ Medium confidence (standard Google API behavior; `Status` schema present in discovery; verify against a real 4xx during implementation and don't rely solely on `status` spelling).
- **Retry guidance:** exponential backoff + jitter on `429 RESOURCE_EXHAUSTED` / `503 UNAVAILABLE` / `408` / `5xx`; do not retry `400`, `402`, `403`; official SDKs retry transient errors up to 4 times (≈1 s initial, 60 s max delay). ✅ ([troubleshooting](https://aistudio.google.com/docs/troubleshooting.md))
- **`gemini-transcribe-1` rate limits** (per project, interactive): Free tier 30 RPM / 100k TPM / 300 RPD; Tier 1 150 / 1M / 1,500; Tier 2 1,000 / 2M / unlimited; Tier 3 4,000 / 5M / unlimited. ✅ ([rate limits](https://aistudio.google.com/docs/rate-limits.md))
- **Pricing (context, not needed for client):** `gemini-transcribe-1` paid tier $1.25 / 1M audio input tokens and $7.50 / 1M text output tokens, estimated ~$0.0032/min blended; free tier available (free-tier data may be used to improve products). ✅ ([model page](https://aistudio.google.com/docs/models/gemini-transcribe-1.md))

### 1.9 OpenAI-compatible endpoint

- Base URL: `https://generativelanguage.googleapis.com/v1beta/openai/`; auth `Authorization: Bearer $GEMINI_API_KEY`. ✅ ([OpenAI compatibility](https://aistudio.google.com/docs/openai.md))
- **Audio works through `POST /v1beta/openai/chat/completions`** with a content part:
  `{"type":"input_audio","input_audio":{"data":"<base64>","format":"wav"}}`, plain prompt text e.g. `"Transcribe this audio file."`, model e.g. `gemini-helium`; read `choices[0].message.content`. ✅
- **There is no OpenAI `/audio/transcriptions` endpoint documented** in the Gemini OpenAI-compatibility page (only chat completions, images, embeddings, models, batch, video noted). Treat `/v1beta/openai/audio/transcriptions` as unavailable. ⚠️ (absence from official docs; do not build on it).
- The OpenAI-compatible "audio understanding" example has no `file`/multipart mode — base64 only. ✅

### 1.10 Gotchas

1. Old `ai.google.dev` doc URLs redirect to `aistudio.google.com`; use `aistudio.google.com/docs/*.md`.
2. `gemini-transcribe-1` is documented on **`v1beta`**; do not assume `v1` exposes it (discovery shows both API versions, but all Transcribe samples use `v1beta`). ⚠️
3. `generateContent` is described as legacy relative to the Interactions API but remains supported and is what the Transcribe guide documents — pin `v1beta` and the documented JSON shape.
4. Inline-data size limit is ambiguous across pages (20 MB audio guide vs 100 MB comparison table) — for 5–60 s WAV, inline is safe; use Files API above ~15–20 MB total request size.
5. Files API files expire after 48 h; `gemini-transcribe-1` does not support context caching.
6. Some models silently ignore `temperature`/`topP`/`topK` (Gemini 3.5/3.6/3.7/3.8 Flash and Gemini 4); don't rely on sampling params. ([troubleshooting](https://aistudio.google.com/docs/troubleshooting.md))
7. `audioTranscription.words[].startOffset`/`endOffset` are duration strings (`"0.100s"`), not numbers.
8. Unrestricted **standard** API keys are rejected; use a new auth key or a Gemini-API-restricted key.

---

## 2. Deepgram

### 2.1 Endpoint and request encoding

Single synchronous call; **no separate upload step** for local audio. ✅ ([pre-recorded guide](https://developers.deepgram.com/docs/pre-recorded-audio.md), [API reference](https://developers.deepgram.com/reference/speech-to-text/listen-pre-recorded.md))

```http
POST https://api.deepgram.com/v1/listen?model=nova-3&smart_format=true&language=en
Authorization: Token <DEEPGRAM_API_KEY>
Content-Type: audio/wav

<raw WAV bytes>            # --data-binary @clip.wav
```

- **Query parameters** carry all options; the **body is either raw audio bytes** (set `Content-Type` to the audio MIME type, e.g. `audio/wav`) **or JSON** `{"url": "https://..."}` with `Content-Type: application/json` for a remote file. ✅
- No multipart form. ✅

### 2.2 Auth

- API key: **`Authorization: Token <API_KEY>`** (note the literal word `Token`, not `Bearer`). ✅ ([pre-recorded guide](https://developers.deepgram.com/docs/pre-recorded-audio.md))
- `Authorization: Bearer <JWT>` is accepted for **JWT** credentials (bearer token auth), not for API keys. ✅ ([API reference auth section](https://developers.deepgram.com/reference/speech-to-text/listen-pre-recorded.md))

### 2.3 Models

Exact strings from the reference's `model` enum and model/language overview ([API reference](https://developers.deepgram.com/reference/speech-to-text/listen-pre-recorded.md), [models & languages](https://developers.deepgram.com/docs/models-languages-overview.md)):

| Model | Notes |
| --- | --- |
| `nova-3` / `nova-3-general` | **Recommended default** — highest-performing general ASR, batch + streaming, multilingual + keyterm prompting. |
| `nova-3-medical`, `nova-3-pharma` | Domain models (medical/pharma). |
| `nova-2` / `nova-2-general`, `nova-2-meeting`, `nova-2-finance`, `nova-2-conversationalai`, `nova-2-voicemail`, `nova-2-video`, `nova-2-medical`, `nova-2-drivethru`, `nova-2-automotive`, `nova-2-atc` | For languages not yet on Nova-3 and filler-word identification. |
| `nova` / `nova-general` / `nova-phonecall` / `nova-medical` | Legacy Nova 1. |
| `enhanced` / `enhanced-general` / `enhanced-meeting` / `enhanced-phonecall` / `enhanced-finance` | Lower WER than base; keyword boosting. |
| `base` / `base-general` / `base-meeting` / `base-phonecall` / `base-finance` / `base-conversationalai` / `base-voicemail` / `base-video` | Legacy/cheap. |
| `whisper`, `whisper-tiny`, `whisper-base`, `whisper-small`, `whisper-medium`, `whisper-large` | Deepgram Whisper Cloud; separate rate limits (15 concurrent paid / 5 PAYG) and 20 min processing cap. |
| Flux (`flux-general-en`, `flux-general-multi`, …) | Streaming/conversational STT only; not a batch pre-recorded choice. |

**Default gotcha:** if `model` is omitted the API defaults to `base` (pre-recorded guide: "Removing this parameter defaults to `model=base`"; reference says default `base-general`). **Always send `model=nova-3` explicitly.** ✅

### 2.4 Audio formats and limits

- Nearly all common formats/encodings (docs claim 100+); listed examples: MP3, MP4, MP2, AAC, WAV, FLAC, PCM, M4A, Ogg, Opus, WebM. You generally don't have to specify the format; setting `encoding` (`linear16`, `flac`, `mulaw`, `amr-nb`, `amr-wb`, `opus`, `speex`, `g729`) can save preprocessing. ✅ ([supported audio formats](https://developers.deepgram.com/docs/supported-audio-formats.md), [API reference](https://developers.deepgram.com/reference/speech-to-text/listen-pre-recorded.md))
- **Max file size 2 GB**; **up to 100 concurrent requests** per project for Nova/Base/Enhanced; requests exceeding **10 min** processing (Nova/Base/Enhanced) or 20 min (Whisper) return **`504: Gateway Timeout`**. ✅ ([pre-recorded guide limits](https://developers.deepgram.com/docs/pre-recorded-audio.md))
- No documented minimum duration (a 5–60 s WAV is trivially fine). ✅

### 2.5 Language semantics

- `language`: BCP-47 tag, **default `en`**; supported values depend on the model (Nova-3 has a large monolingual list and a multilingual set: `af, ar, be, bn, bs, bg, ca, zh-HK, zh, zh-CN, zh-Hans, hr, cs, da, nl, en, en-US, en-GB, en-AU, en-NZ, en-IN, en-CA, et, fi, nl-BE, fr, gl, de, el, gu, he, hi, hu, id, it, ja, kn, ko, lv, lt, mk, ms, mr, no, fa, pl, pt, ro, ru, sr, sk, sl, es, sv, tl, ta, te, th, tr, uk, vi, xh, zu`). ✅ ([models & languages](https://developers.deepgram.com/docs/models-languages-overview.md))
- `detect_language` (boolean or list of languages): detect dominant language; response exposes `results.channels[0].detected_language` and `alternatives[0].languages`. ✅ ([API reference](https://developers.deepgram.com/reference/speech-to-text/listen-pre-recorded.md))
- Multilingual code-switching on Nova-3: `language=multi`; optionally repeat `language_hint=<code>` to bias detection (a code outside the Nova-3 multilingual list → HTTP 400). Response includes per-word/per-transcript `languages` and `languages_hinted`. ✅

### 2.6 Prompt / vocabulary

- `keyterm` (repeatable list of strings): key-term prompting, **only compatible with Nova-3**, plain terms only — no weights, no commas/semicolons/newlines; repeat the parameter for multiple terms; join multi-word phrases with `%20`/`+`. A `term:0.15` weight is silently ignored and treated literally. ✅
- `keywords` (legacy): boost/suppress terms; **not supported with Nova-3** (use `keyterm`). ✅
- Other formatting controls: `smart_format`, `punctuate`, `numerals`, `measurements`, `dictation` (dictation mode for dictated speech), `paragraphs`, `utterances`, `utt_split` (default 0.8 s), `filler_words`, `profanity_filter`, `replace`, `search`, `redact`, `diarize`/`diarize_model` (`latest`/`v1`/`v2`, batch), `multichannel`, `mip_opt_out`, `tag`, `extra`, `callback` / `callback_method` (async/callback mode). ✅ ([API reference](https://developers.deepgram.com/reference/speech-to-text/listen-pre-recorded.md))

### 2.7 Response shape

From the documented 200 response ([API reference](https://developers.deepgram.com/reference/speech-to-text/listen-pre-recorded.md), [pre-recorded guide](https://developers.deepgram.com/docs/pre-recorded-audio.md)):

| Path | Meaning |
| --- | --- |
| `results.channels[0].alternatives[0].transcript` | **Transcript text** (first channel, top alternative). |
| `results.channels[0].alternatives[0].confidence` | Overall confidence 0–1. |
| `results.channels[0].alternatives[0].words[]` | `word`, `start`, `end` (seconds from stream start), `confidence`, `punctuated_word` (when `smart_format=true`), `speaker`, `speaker_confidence`, `language` (Nova-3 multilingual). |
| `results.channels[0].alternatives[0].paragraphs` | `transcript` + `paragraphs[]` (`sentences[]`, `num_words`, `start`, `end`) when `paragraphs=true`. |
| `results.channels[0].detected_language` / `.alternatives[0].languages[]` | Present when language detection/multi is enabled. |
| `results.utterances[]` | `start`, `end`, `confidence`, `channel`, `transcript`, `words[]`, `speaker`, `languages[]`, `id` when `utterances=true`. |
| `metadata.request_id`, `.sha256`, `.created`, `.duration` (seconds), `.channels`, `.models[]`, `.model_info{<uuid>:{name,version,arch}}` | Request/audio metadata (duration lives here; there is no top-level `duration`). |
| `results.channels[0].alternatives[0].entities[]`, `summaries[]`, `topics[]`, ... | Feature-gated extras. |

- **Transcript is not stored** by Deepgram — the response is the only copy ("Deepgram does not store transcripts"). ✅
- Response is synchronous 200 for normal requests; with `callback`, the response becomes `{"request_id": "..."}` (`ListenV1AcceptedResponse`). ✅

### 2.8 Errors

Error body shape (documented examples): `{"err_code": "...", "err_msg": "...", "request_id": "..."}` — some 400 JSON cases use `{"category":"INVALID_JSON","message":"...","details":"..."}`. ✅ ([errors](https://developers.deepgram.com/docs/errors.md))

| Status | `err_code` / meaning |
| --- | --- |
| 400 | `Invalid JSON submitted`, `Bad Request: failed to process audio: corrupt or unsupported data`, `INVALID_QUERY_PARAMETER`, unknown model/language combo (`Bad Request: No such model/language/tier combination found.`) |
| 401 | `INVALID_AUTH` ("Invalid credentials.") or `INSUFFICIENT_PERMISSIONS` |
| 402 | `ASR_PAYMENT_REQUIRED` (insufficient credits) |
| 403 | `INSUFFICIENT_PERMISSIONS` (project lacks access to requested model) |
| 422 | `ASR_UNPROCESSABLE_ENTITY` (incomplete/interrupted audio upload) |
| 429 | `TOO_MANY_REQUESTS` — exponential backoff recommended |
| 500/502/503/504 | server/transient; `503` example uses `error_code`/`err_msg`; `504` for processing timeout |

### 2.9 Gotchas

1. **Auth header is `Authorization: Token <key>`**, not `Bearer`.
2. **`model` defaults to `base`/`base-general`** if omitted — always pass `model=nova-3`.
3. Query params are URL-encoded; repeat `keyterm`/`language_hint` rather than comma-joining.
4. `keyterm` only works on Nova-3; `keywords` is rejected/ignored on Nova-3.
5. Raw body requires the correct `Content-Type` (`audio/wav`); JSON body requires `Content-Type: application/json`. Wrong content-type produces "corrupt or unsupported data"-style 400s.
6. Word timestamps are **seconds**; audio duration is at `metadata.duration`.
7. `smart_format` adds `punctuated_word`; if reconstructing text from words, prefer `punctuated_word` when present.
8. No transcript persistence — persist `transcript` client-side.

---

## 3. AssemblyAI

AssemblyAI now offers **two different products** that matter for a 5–60 s clip; pick deliberately:

1. **Sync STT** — single-request synchronous transcription (`POST https://sync.assemblyai.com/v1/transcribe`), no polling; up to 20 min / 256 MB; model `universal-3-6-pro`. **Ideal for our short-clip adapter.** ✅ ([Sync quickstart](https://www.assemblyai.com/docs/sync-stt/getting-started/transcribe-a-short-audio-file.md))
2. **Pre-recorded STT** — async two-step (upload → create → poll) with `assemblyai-stt-3-7`; up to 10 h / 5 GB; richer options (diarization, prompting, keyterms, language detection). ✅ ([Pre-recorded quickstart](https://www.assemblyai.com/docs/pre-recorded-audio/getting-started/transcribe-an-audio-file.md), [model selection](https://www.assemblyai.com/docs/pre-recorded-audio/select-the-speech-model.md))

### 3.1 Auth

- **Pre-recorded:** `authorization: <API_KEY>` — **raw key, no `Bearer` prefix**. The errors reference explicitly lists "A common cause is a `Bearer` prefix" for the `401 Authentication error, API token missing/invalid`. ✅ ([errors](https://www.assemblyai.com/docs/errors.md), [quickstart](https://www.assemblyai.com/docs/pre-recorded-audio/getting-started/transcribe-an-audio-file.md))
- **Sync STT:** `Authorization: <API_KEY>`; a `Bearer ` prefix is optional for HTTP calls. ✅ ([Sync quickstart](https://www.assemblyai.com/docs/sync-stt/getting-started/transcribe-a-short-audio-file.md))
- EU endpoints: swap `api.assemblyai.com` → `api.eu.assemblyai.com` (pre-recorded); Sync has regional endpoints (see [endpoints & data zones](https://www.assemblyai.com/docs/sync-stt/endpoints-and-data-zones.md) — not fetched in detail). ✅

### 3.2 Sync STT — single request (recommended for 5–60 s)

```http
POST https://sync.assemblyai.com/v1/transcribe
Authorization: <ASSEMBLYAI_API_KEY>
X-AAI-Model: universal-3-6-pro
Content-Type: multipart/form-data

config={"language_codes":["en"],"timestamps":true}   (multipart part, application/json; optional)
audio=@clip.wav;type=audio/wav                        (multipart part; REQUIRED)
```

- `X-AAI-Model: universal-3-6-pro` is **required on every request** (the `/v1/warm` call also takes it). ✅
- `config` JSON part: `language_codes` (single code or list of codes; omitted = no steering), `timestamps` (opt-in per-word `start`/`end` in ms), `sample_rate` + `channels` (required for raw PCM), `prompt`/keyterms (see [prompting](https://www.assemblyai.com/docs/sync-stt/prompting-and-keyterms.md)), model. Put `config` **before** `audio` (both orders work; config-first lets transcription start during upload). ✅
- Raw PCM: `audio` part Content-Type `audio/pcm`, plus `sample_rate` and `channels` in `config`. ✅
- **Limits:** duration **80 ms – 20 min**, **≤256 MB**, server deadline **30 s** (504 `Inference Timeout`); formats WAV, raw PCM (S16LE), AAC, MP3, M4A, Ogg/Opus, FLAC, WebM. WAV/PCM constraints: **16-bit only**, mono or stereo (stereo down-mixed), sample rates **8000, 16000, 22050, 24000, 32000, 44100, 48000 Hz**. **No URL ingestion.** ✅ ([audio requirements](https://www.assemblyai.com/docs/sync-stt/audio-requirements.md))
- **Response 200:**

```json
{
  "text": "Hi, I'm calling about my Best Buy order...",
  "words": [{"text": "Hi", "confidence": 0.91}],
  "confidence": 0.87,
  "audio_duration_ms": 101567,
  "session_id": "eb92c4ff-4bbb-429f-9b99-7279d7fe738f",
  "request_time_ms": 243.7
}
```

  `words[]` are `{text, confidence}` and only gain `start`/`end` (ms) when `timestamps: true`; `audio_duration_ms` in ms; `words` split/tokenization is model-defined. ✅
- **Errors (RFC 9457 `application/problem+json`):** `{"status", "title", "detail"}`; `title` is the stable identity (e.g. `Bad Audio`, `Audio Too Short`, `Bad Request`, `Unauthorized`, `Audio Too Large`, `Unsupported Media Type`, `Too Many Requests`, `Service Unavailable`, `Inference Timeout`, `Inference Error`). SDKs map `title` to snake_case `error_code` (`bad_audio`, `audio_too_large`, `capacity_exceeded`, …) and expose `Retry-After` on 429/503. Statuses: 400/401/413/415/429/500/503/504. ✅ ([Sync errors](https://www.assemblyai.com/docs/sync-stt/getting-started/transcribe-a-short-audio-file.md), [errors & limits](https://www.assemblyai.com/docs/errors.md))
- **Rate limits:** 200 RPM (free and paid) → 429 `Too Many Requests` with `Retry-After`; `503 Capacity Exceeded` retry after `Retry-After`. ✅ ([errors & limits](https://www.assemblyai.com/docs/errors.md))
- **Pre-warm:** `GET https://sync.assemblyai.com/v1/warm` with `X-AAI-Model: universal-3-6-pro` (unauthenticated) through the same HTTP client/connection pool as the transcribe call; idle connections are evicted after seconds to minutes. ✅
- Supported languages (Sync): 34 codes — `en, es, de, fr, it, pt, tr, nl, sv, no, da, fi, hi, vi, he, ur, en_au, en_uk, ko, ca, gl, ru, ro, et, fa, yue, af, mr, zu, xh, nn, ar, ja, zh`. Anything outside is a 400 listing the valid set. ✅ ([language selection](https://www.assemblyai.com/docs/sync-stt/language-selection.md))

### 3.3 Pre-recorded STT — full upload → create → poll flow

**Step 1 — upload local file** ([upload reference](https://www.assemblyai.com/docs/pre-recorded-audio/api-reference/files/upload.md)):

```http
POST https://api.assemblyai.com/v2/upload
authorization: <ASSEMBLYAI_API_KEY>
Content-Type: application/octet-stream

<raw file bytes>          # curl --data-binary @clip.wav
```

Response `200`: `{"upload_url": "https://cdn.assemblyai.com/upload/<uuid>"}`. **Use raw bytes**: `-d`/`--data`, a JSON body, or a file-path string yields a successful `upload_url` that later fails with `Transcoding failed. File type application/json` / `text/plain`. Empty body → `422` plain-text `Upload failed, please try again...` (not JSON). Uploads must be transcribed with an API key from the same project (otherwise `403 Cannot access uploaded file`). ✅

**Step 2 — create the transcript** ([submit reference](https://www.assemblyai.com/docs/pre-recorded-audio/api-reference/transcripts/submit.md)):

```http
POST https://api.assemblyai.com/v2/transcript
authorization: <ASSEMBLYAI_API_KEY>
content-type: application/json

{
  "audio_url": "https://cdn.assemblyai.com/upload/<uuid>",
  "speech_models": ["assemblyai-stt-3-7"],
  "language_detection": true,
  "prompt": "Dictation about cloud providers",
  "keyterms_prompt": ["Hex", "AssemblyAI"]
}
```

- `audio_url` is required and may be the `upload_url` or any public URL. ✅
- Response `200` is the full transcript object with `id` and `status` (`"processing"`, or `"queued"` when an actual queue forms). ✅

**Step 3 — poll** `GET https://api.assemblyai.com/v2/transcript/{id}` with the same `authorization` header ([status docs](https://www.assemblyai.com/docs/pre-recorded-audio/check-transcript-status.md)):

| `status` | Meaning |
| --- | --- |
| `processing` | Being processed. |
| `queued` | Waiting to be processed (rate-limit queue); normally transcripts go straight to `processing`. |
| `completed` | Success — read `text`, `words`, `utterances`, `language_code`, `audio_duration`, etc. |
| `error` | Failed — read `error` (string). |

- **Polling limit: 60 requests/min per API key + transcript** → `429` with `Retry-After`. Recommended interval in samples: 3 s; **webhooks** (`webhook_url` + `webhook_auth_header_name`/`webhook_auth_header_value`, or `notification_config`) avoid polling. ✅
- Terminal failure causes include unsupported format, missing audio, unreachable URL; server-error failures should be resubmitted. ✅

### 3.4 Models (pre-recorded)

- **`assemblyai-stt-3-7`** — flagship, **recommended default**; 32 languages with native code-switching and contextual prompting. For accounts created **on or after 2026-11-17**, omitting `speech_models` defaults to `["assemblyai-stt-3-7"]`; existing accounts should consult the migration guide. ✅ ([model selection](https://www.assemblyai.com/docs/pre-recorded-audio/select-the-speech-model.md))
- **`universal-2`** — multilingual fallback (99 languages), cost-effective; used automatically for languages STT-3.7 doesn't support when `language_code` is set, or when listed in `speech_models` alongside STT-3.7. ✅
- Deprecated: **`universal-3-5-pro`**, **`universal-3-pro`** — retirement date TBD; after retirement they route to `assemblyai-stt-3-7`. ✅
- `speech_models` priority: STT-3.7 wins for every language it supports regardless of list order; if STT-3.7 is absent, first supported model left-to-right; read **`speech_model_used`** in the completed transcript to know what actually ran. ✅
- **`speech_model` (singular) is deprecated** — sending a current model name in it returns `400`. Use `speech_models: [...]`. ✅ ([errors](https://www.assemblyai.com/docs/errors.md))
- Sync model: **`universal-3-6-pro`** (SDKs still default to retired `universal-3-5-pro`, which routes to `universal-3-6-pro`). ✅

### 3.5 Audio formats and limits (pre-recorded)

- **File size:** ≤ **5 GB** per `/v2/transcript` URL; local files uploaded via `/v2/upload` ≤ **2.2 GB**. **Duration:** **160 ms – 10 h** per file. Formats: "most common audio and video formats — submit as-is, no transcoding needed." ✅ ([quickstart limits](https://www.assemblyai.com/docs/pre-recorded-audio/getting-started/transcribe-an-audio-file.md))
- Rate limits: **5 parallel jobs free / 200+ paid**; 20,000 requests per 5 min across endpoints → 403; 60 polls/min per transcript → 429. ✅ ([errors & limits](https://www.assemblyai.com/docs/errors.md))

### 3.6 Language semantics (pre-recorded)

- `language_code`: one language; if omitted, language is detected automatically. Setting `language_detection: true` **cannot** be combined with `language_code` (`400`), and setting `language_detection: false` without a `language_code` is an error. ✅ ([submit schema](https://www.assemblyai.com/docs/pre-recorded-audio/api-reference/transcripts/submit.md), [errors](https://www.assemblyai.com/docs/errors.md))
- STT-3.7 supports 32 languages (including `en`, `en_us`, `en_uk`, `en_au`, `es`, `fr`, `de`, `it`, `pt`, `af`, `ar`, `yue`, `ca`, `da`, `nl`, `et`, `fi`, `gl`, `he`, `hi`, `ja`, `ko`, `zh`, `mr`, `no`, `nn`, `fa`, `ro`, `ru`, `sv`, `tr`, `ur`, `vi`, `xh`, `zu` — note the doc says "32" while listing 35 entries; treat the list as authoritative). Universal-2: 99 languages. ✅ ([supported languages](https://www.assemblyai.com/docs/pre-recorded-audio/supported-languages.md))
- Language-detection tuning: `language_detection_options.{expected_languages, fallback_language, on_no_speech_detected, localization}`; `language_confidence_threshold`; code switching via `language_codes` (STT-3.7 accepts any number; Universal-2 ≤2 with one `en`). ✅ ([submit schema](https://www.assemblyai.com/docs/pre-recorded-audio/api-reference/transcripts/submit.md))
- Unsupported feature/language combos: with `language_code`, the API rejects (e.g. `"The following models are not available in this language: speaker_labels"`); with `language_detection`, unsupported features are silently omitted. ✅

### 3.7 Prompt / vocabulary (pre-recorded, STT-3.7)

- **`prompt`** — natural-language contextual description (what the audio is about, not how to transcribe; formatting/behavioral instructions are ignored). Docs suggest ≤1,500 words (schema description); prompt levels: domain (2–5 words), scenario (5–15), detailed (20–50). **STT-3.7 only.** ✅ ([prompting](https://www.assemblyai.com/docs/pre-recorded-audio/prompting.md))
- **`keyterms_prompt: string[]`** — up to **1,000** terms for STT-3.7 (200 for Universal-2), max **6 words per phrase**; each word counts toward the limit and actual capacity can be lower due to tokenization/casing. ✅
- Formatting other: `punctuate` (default true), `format_text` (default true), `disfluencies` (default **true** when STT-3.7 runs), `speaker_labels`, `custom_spelling`, `filter_profanity`, `redact_pii*`, `audio_start_from`/`audio_end_at` (ms), `speech_threshold`, `multichannel`. ✅

### 3.8 Response shape (pre-recorded completed transcript)

From the quickstart and submit schema ([quickstart](https://www.assemblyai.com/docs/pre-recorded-audio/getting-started/transcribe-an-audio-file.md), [submit reference](https://www.assemblyai.com/docs/pre-recorded-audio/api-reference/transcripts/submit.md)):

| Path | Meaning |
| --- | --- |
| `id` | UUID; persist it to fetch/retry/delete. |
| `status` | `processing` / `queued` / `completed` / `error`. |
| `text` | Full transcript. |
| `language_code` | Detected or requested language (e.g. `en`, `en_au`). |
| `audio_duration` | Duration **in seconds** (nullable until complete). |
| `confidence` | Overall confidence 0–1. |
| `words[]` | `{text, start, end, confidence, speaker?, speaker_confidence?}` — `start`/`end` in **milliseconds**. |
| `utterances[]` | `{speaker, text, confidence, start, end, words[]}` — `start`/`end` in **milliseconds**; present with `speaker_labels`. |
| `speech_model_used` | Model actually used (e.g. `assemblyai-stt-3-7`). |
| `error` | Failure reason string when `status == "error"` (e.g. `Transcoding failed...`, `Audio duration is too short.`, `No audio stream found...`, `Download error, unable to download <url>`). |
| `metadata.warnings` | Present for some fallback/empty cases (e.g. `on_no_speech_detected: fallback`). |

⚠️ Note the unit mix: `audio_duration` is seconds; word/utterance timestamps are milliseconds. ✅ (both stated in docs).

### 3.9 Error shape

- Pre-recorded HTTP errors: `{"error": "message", "status": "error"}` (schema) — examples: `{"error":"Transcript creation error, audio_url not found"}`, `{"error":"Authentication error, API token missing/invalid"}`, `{"error":"Cannot access uploaded file"}`, `{"error":"Too Many Requests"}` with `Retry-After`. Statuses used: 400, 401, 403, 404, 422 (upload; plain text), 429, 500, 503, 504. ✅ ([errors](https://www.assemblyai.com/docs/errors.md), [upload reference](https://www.assemblyai.com/docs/pre-recorded-audio/api-reference/files/upload.md))
- Sync HTTP errors: RFC 9457 `application/problem+json` `{"status","title","detail"}` (see §3.2). ✅

### 3.10 Gotchas

1. **No `Bearer` prefix on pre-recorded auth** (causes 401); Sync accepts either.
2. **Two different base hosts:** `api.assemblyai.com` (pre-recorded/upload) vs `sync.assemblyai.com` (Sync STT).
3. Pre-recorded is **asynchronous**; account for polling (≥3 s interval, ≤60 polls/min) or use a webhook.
4. **`speech_models` (array) replaces `speech_model` (singular, now 400)**; default depends on account creation date (2026-11-17 cutoff).
5. Upload must be **raw bytes** (`Content-Type: application/octet-stream`); don't use JSON/`-d`.
6. Polling `GET /v2/transcript/{id}` returns a *transcript object* whose `status: "error"` is distinct from an HTTP error body; check `error` on the transcript.
7. `audio_duration` seconds vs word timings ms.
8. Sync requires `X-AAI-Model`; audio ≤120 s only for `/v1/transcribe/live` (used by SDKs) — over HTTP use `/v1/transcribe` for up to 20 min. WAV must be 16-bit.
9. STT-3.7 vs Universal-2 routing: set `language_detection: true` and list `["assemblyai-stt-3-7","universal-2"]` if 99-language fallback is wanted.

---

## 4. ElevenLabs

### 4.1 Endpoint and request encoding

Single synchronous multipart POST; async only if `webhook=true`. ✅ ([convert reference](https://elevenlabs.io/docs/api-reference/speech-to-text/convert.md))

```http
POST https://api.elevenlabs.io/v1/speech-to-text
xi-api-key: <ELEVENLABS_API_KEY>
Content-Type: multipart/form-data

model_id=scribe_v3
file=@clip.wav
language_code=en
timestamps_granularity=word
```

- **`model_id` is required** (no default documented). ✅
- **`file`** (binary) or `source_url` or deprecated `cloud_storage_url` — exactly one must be provided. `file` must be ≥**100 ms** and <**5.0 GB**. ✅
- All other options are form fields: `language_code`, `secondary_language_codes[]`, `keyterms[]`, `diarize`, `num_speakers`, `diarization_threshold`, `timestamps_granularity` (`word` | `character`), `tag_audio_events`, `no_verbatim`, `numbers_format` (`digits`|`words`, v3), `transcript_edit`, `entity_detection`, `entity_redaction*`, `file_format` (`pcm_s16le_16` | `other`), `temperature`, `seed`, `use_multi_channel`, `multichannel_output_style`, `webhook`, `webhook_id`, `webhook_metadata`. ✅
- Query params: `enable_logging` (default true; `false` = zero-retention for enterprise), `token` (single-use token from `POST /v1/single-use-token/batch_scribe`, valid 15 min, alternative auth for frontend clients). ✅
- Servers: `https://api.elevenlabs.io` (default), `https://api.us.elevenlabs.io`, `https://api.eu.residency.elevenlabs.io`, `https://api.in.residency.elevenlabs.io`, `https://api.sg.residency.elevenlabs.io`. ✅

### 4.2 Auth

- **`xi-api-key: <API_KEY>`** header. ✅ ([authentication](https://elevenlabs.io/docs/api-reference/authentication.md))
- Alternative: `?token=<single-use token>` query param. No Bearer-API-key auth is documented for this API. ✅
- API keys can have scope restrictions, credit quotas, and IP allowlisting (non-allowlisted IPs → 403). ✅

### 4.3 Models

Current batch/STT model IDs ([models overview](https://elevenlabs.io/docs/overview/models.md), [STT quickstart](https://elevenlabs.io/docs/eleven-api/guides/cookbooks/speech-to-text.md), [models table](https://elevenlabs.io/docs/overview/models.md#models-overview)):

| Model ID | Status / use |
| --- | --- |
| **`scribe_v3`** | **Recommended default for recorded audio** — "our most accurate speech recognition model for recorded audio"; 27% fewer word errors than v2 on FLEURS; diarization ≤32 speakers; inferred speaker names; numbers format; secondary languages; keyterms ≤1,000; entity detection; transcript editing; word timestamps. Confirmed as `model_id="scribe_v3"` in the official STT quickstart (SDK + CLI examples). ✅ |
| `scribe_v2` | Previous state-of-the-art; still listed and valid; API reference examples still use `scribe_v2`. |
| `scribe_v2_medical` | Clinical/medical batch model (same request shape/price as v2). |
| `scribe_v1` | Deprecated; requests naming `scribe_v1*` are now transcribed by `scribe_v3` (v3 pricing/concurrency). ([2026-11-30 changelog](https://elevenlabs.io/docs/changelog/2026/11/30.md)) |
| `scribe_v3_live`, `scribe_v3_live_medical`, `scribe_v2_realtime` | Realtime WebSocket models — not for the batch endpoint. |

⚠️ **Doc inconsistency:** the "Models overview" table in `overview/models.md` lists `scribe_v2`, `scribe_v2_realtime`, `scribe_v2_medical` but has **no `scribe_v3` row** (it describes Scribe v3 in prose and labels `scribe_v2` "succeeded by `scribe_v3`"); the official quickstart and changelog use `scribe_v3` / `scribe_v3_live` directly. Use `scribe_v3`; if a workspace rejects it, fall back to `scribe_v2` (and verify with `GET /v1/models`). ✅/⚠️

`GET https://api.elevenlabs.io/v1/models` lists available `model_id`s ([list models](https://elevenlabs.io/docs/api-reference/models/list.md)); it needs a key, so a runtime/`models` probe is the most reliable capability check.

### 4.4 Audio formats and limits

- **Max file size 5 GB; max duration 15 h** (standard mode) or 15 h combined across channels in multi-channel mode; **min 100 ms** audio. ✅ ([convert reference](https://elevenlabs.io/docs/api-reference/speech-to-text/convert.md), [STT capabilities](https://elevenlabs.io/docs/overview/capabilities/speech-to-text.md))
- **Formats:** audio `aac`, `x-aac`, `x-aiff`, `ogg`, `mpeg`, `mp3`, `mpeg3`, `x-mpeg-3`, `opus`, `wav`, `x-wav`, `webm`, `flac`, `x-flac`, `mp4`, `aiff`, `x-m4a`; video `mp4`, `x-msvideo`, `x-matroska`, `quicktime`, `x-ms-wmv`, `x-flv`, `webm`, `mpeg`, `3gpp`. In short: AAC, AIFF, OGG, MP3, OPUS, WAV, FLAC, M4A, WebM (+ video containers). ✅ ([capabilities FAQ](https://elevenlabs.io/docs/overview/capabilities/speech-to-text.md))
- `file_format=pcm_s16le_16`: input must be **16-bit PCM, 16 kHz, mono, little-endian**, for lower latency than encoded audio. Otherwise leave `file_format` unset/`other`. ✅
- Webhooks: configure batch webhooks; `webhook=true` makes the POST return **`202`** early with `{"message", "request_id", "transcription_id"}` and deliver results later. ✅

### 4.5 Language semantics

- `language_code`: **ISO-639-1 or ISO-639-3** code, optional; defaults `null` → language predicted automatically. Docs examples use `"en"` and `"eng"`. ✅
- `language_probability`: confidence 0–1 of detected language. ✅
- `secondary_language_codes[]`: additional ISO-639-1/3 codes for multilingual audio (`scribe_v3`). ✅
- 90+ languages; response `language_code` example is `"en"` though the field description says e.g. `'eng'` for English. Treat as an opaque language string and normalize (map both `en` and `eng` → `en`). ⚠️
- Scribe does not translate; speech is transcribed in the spoken language. ✅

### 4.6 Prompt / vocabulary

- **`keyterms[]`**: up to **1,000** terms (≤50 chars each, ≤5 words after normalization; unsupported chars `< > { } [ ] \`); +**20% surcharge**; >100 keyterms triggers a minimum billable duration of 20 s. Supported by Scribe v3/v2/medical. ✅
- No general free-text "prompt"/context parameter for batch STT is documented. ✅
- `transcript_edit`: natural-language instruction (≤2,000 chars) applied to the final transcript; result in `edited_transcript` alongside the original; +30% surcharge; cannot combine with `entity_detection`, `entity_redaction`, `use_multi_channel`; not available in data-residency environments. ✅
- `no_verbatim`: removes fillers/false starts/non-speech sounds (v3, v2, v2_medical). ✅
- `diarize` + `num_speakers`/`diarization_threshold`; `infer_speaker_names` (maps `speaker_names`); `tag_audio_events`; `entity_detection`. ✅

### 4.7 Response shape

Synchronous `200` → **`SpeechToTextChunkResponseModel`** ([convert reference](https://elevenlabs.io/docs/api-reference/speech-to-text/convert.md)):

| Path | Meaning |
| --- | --- |
| `text` | Raw transcript text (required). |
| `language_code` | Detected/requested language code (required; e.g. `"en"`). |
| `language_probability` | Detection confidence 0–1 (required). |
| `words[]` | Required list; each `{text, type:"word"\|"spacing"\|"audio_event", logprob, start?, end?, speaker_id?, characters?, channel_index?}`. `start`/`end` are **seconds**; `spacing` entries are whitespace tokens; `audio_event` entries are non-speech sounds. |
| `audio_duration_secs` | Duration in seconds (optional/nullable). |
| `transcription_id` | Optional ID; use `GET /v1/speech-to-text/transcripts/{transcription_id}` to re-fetch. |
| `channel_index` | For multi-channel input. |
| `entities[]` | `{text, entity_type, start_char, end_char}` when entity detection is on. |
| `edited_transcript` | `{kind:"transcript", text, edited_text, ...}` or `{kind:"error", error_type, message}` when `transcript_edit` was requested. |
| `speaker_names` | Map `speaker_id → name` when `infer_speaker_names=true`. |

- If `use_multi_channel=true` (default `separate`): response is `MultichannelSpeechToTextResponseModel` `{transcripts: [ChunkResponseModel...], transcription_id, audio_duration_secs}`. `multichannel_output_style=combined` keeps the single-transcript shape with `channel_index` on words. ✅
- `202` when `webhook=true`: `SpeechToTextWebhookResponseModel` `{message, request_id, transcription_id}`. ✅
- Webhook payloads use the same transcript models. ✅
- Error `422`: `{"detail":[{"loc":[...],"msg":"...","type":"..."}]}`. ✅

### 4.8 Errors

- `422 Unprocessable Entity`: `{"detail": [ValidationError...]}` on validation failures (e.g. missing `model_id`, bad enum). ✅ ([convert reference errors](https://elevenlabs.io/docs/api-reference/speech-to-text/convert.md))
- Other statuses (`401` bad key, `403` IP allowlist/scope, `429` concurrency/rate, `5xx`) return JSON error bodies; the fetched reference only enumerates 422 in detail. ❓ (parse `detail` message / HTTP status generically; log response body).
- Concurrency: Speech-to-Text has plan-based concurrency limits (Free 8, Starter 12, Creator 20, Pro 40, Scale/Business 60, Enterprise elevated); response headers include `current-concurrent-requests` and `maximum-concurrent-requests`. ✅ ([models overview](https://elevenlabs.io/docs/overview/models.md#concurrency-and-priority))

### 4.9 Gotchas

1. **`model_id` is mandatory**; examples/docs disagree on `scribe_v2` vs `scribe_v3` — use `scribe_v3`, fall back to `scribe_v2` if needed.
2. `language_code` accepts ISO-639-1 or ISO-639-3; response may return 2- or 3-letter codes — normalize.
3. `words[]` includes **`spacing`** entries (whitespace tokens) — filter to `type == "word"` (and optionally `audio_event`) when building word lists.
4. Timestamps in the response are **seconds** (floats); `timestamps_granularity=word` gives word-level, `character` also fills `characters[]`.
5. `keyterms` has a 20% surcharge and >100 terms forces ≥20 s billing; `transcript_edit` +30% and restricted.
6. `file_format=pcm_s16le_16` requires 16 k mono LE PCM; omit it for normal WAV containers.
7. 100 ms minimum audio; 5 GB maximum.
8. `source_url` is the current field; `cloud_storage_url` is deprecated.
9. Regional hosts exist; pick the workspace-residency host if applicable.

---

## 5. Speechmatics (brief)

### 5.1 Endpoint, auth, request encoding

Batch Jobs API, asynchronous with optional **`wait`** to make one call synchronous. ✅ ([create job](https://docs.speechmatics.com/api-ref/batch/create-a-new-job.md), [synchronous](https://docs.speechmatics.com/speech-to-text/batch/synchronous.md), [auth](https://docs.speechmatics.com/get-started/authentication.md))

```http
POST https://eu1.asr.api.speechmatics.com/v2/jobs/?wait=60&format=txt
Authorization: Bearer <SPEECHMATICS_API_KEY>
Content-Type: multipart/form-data

data_file=@clip.wav
config={"type":"transcription","transcription_config":{"model":"enhanced","language":"en"}}
```

- **Auth:** `Authorization: Bearer <API_KEY>` (or a temporary JWT). ✅
- **Regions:** `eu1`, `us1`, `au1` (all customers); `eu2`/`us2` enterprise failover. Job is pinned to the endpoint used for create and retrieval. Melia 1/Oak 1 available on EU1/US1/AU1 only. ✅
- **Body:** multipart `data_file` (binary) **or** JSON config `fetch_data.url` (remote URL) — the file itself is not in the JSON. `config` is a JSON **string** part. ✅
- **Synchronous trick:** `POST /v2/jobs/?wait=<sec>&format=txt|json-v2|srt` blocks up to the server-capped wait; response is **always HTTP 201** and includes top-level `status` (`created` / `done` / `rejected` / `deleted`) and, when `done`, the transcript under the format key (`txt` string, or `json-v2` object). `wait` is SaaS-on-Cloud only; no default wait on `POST /jobs`. ✅
- If `wait` elapses: `{"id": "...", "status": "created"}` — retry with `GET /v2/jobs/{jobid}/transcript?wait=30&format=txt` (200 or 404 if not ready; `wait` capped server-side) or poll `GET /v2/jobs/{jobid}`. GET endpoints have a default wait of ~5 s (unspecified, may change); `wait=0` returns immediately. ✅

### 5.2 Models

- **`enhanced`** — highest accuracy, single-language; **recommended default for short dictation** when accuracy matters. `domain: "medical"` selects Enhanced Medical.
- **`standard`** — fastest; **this is what you get if `model` is omitted** ("If you do not set it, the `standard` model is used"). Always send `model` explicitly. ⚠️/✅
- **`melia-1`** — automatic multilingual (55+ languages, code-switching), set `model:"melia-1"`, `language:"multi"`; reduced feature set (no confidence scores, no custom-vocab formatting features, etc. on batch — see models table).
- **`oak-1`** — multilingual healthcare audio; `language:"multi"`.
- `operating_point` is deprecated in SaaS and maps to `model`. ✅ ([models](https://docs.speechmatics.com/speech-to-text/models.md))

### 5.3 Audio, languages, vocabulary

- **Formats:** `wav`, `mp3`, `aac`, `ogg`, `mpeg`, `amr`, `m4a`, `mp4`, `flac` — exhaustive; headerless/raw formats not supported. Optimal: **16-bit 16 kHz mono WAV** (no preprocessing, fastest for very short files). ✅ ([input](https://docs.speechmatics.com/speech-to-text/batch/input.md))
- **Limits:** file <**1 GB** in the `POST /jobs` body (larger → use `fetch_data.url`); rate guidance 10 new jobs/s POST, 50 job-status GET/s; 20,000 concurrent jobs → 429 `Max concurrent running jobs exceeded`; **audio/transcripts stored 7 days**, then 404 / status `expired`. ✅ ([limits](https://docs.speechmatics.com/speech-to-text/batch/limits.md))
- **Language:** `transcription_config.language` — ISO-639-1 (or 3-letter) code (e.g. `en`, `es`); `auto` detects language (Batch only, via language-identification config); packs exist for bilingual audio (`ar_en`, `en_ms`, `cmn_en`, `cmn_en_ms_ta`, `en_ta`, `tl`; `es` + `domain:"bilingual-en"`). `language` is not marked `required` in the schema but every documented example sets it; treat as required. ⚠️ ([languages](https://docs.speechmatics.com/speech-to-text/languages.md))
- **Vocabulary:** `transcription_config.additional_vocab: [{"content":"Speechmatics","sounds_like":["speechmatics"]}, ...]`; >20,000 items → 400 `Job rejected`. `transcript_filtering_config.replacements` / `remove_disfluencies`; `diarization: none|speaker|channel`; `enable_entities`; `output_locale`. ✅
- **Response (json-v2 transcript):** `format` (schema version, e.g. `"2.9"`), `job{id,duration (seconds),data_name,created_at,tracking?}`, `metadata{transcription_config,language_pack_info,language_identification?}`, `results[]` where each item has `type: "word"|"punctuation"|"entity"`, `start_time`, `end_time` (seconds), `channel?`, `speaker?`, `volume?`, `is_eos?`, `attaches_to?`, and `alternatives: [{content, confidence, language, speaker?, display?}]`; optional `speakers[]`, `translations`, `summary`, `sentiment_analysis`, `topics`, `chapters`, `audio_events`. For plain text use `format=txt` or join `alternatives[0].content` in order (word delimiter from `metadata.language_pack_info.word_delimiter`). ✅ ([output](https://docs.speechmatics.com/speech-to-text/batch/output.md), [transcript reference](https://docs.speechmatics.com/api-ref/batch/get-the-transcript-for-a-transcription-job.md))
- **Statuses:** wait-result `created|done|rejected|deleted`; `GET /jobs/{id}` response uses `job.status` = `running|done|rejected` (doc terminology differs — handle both `created` and `running` as "in progress"). ⚠️ ([output](https://docs.speechmatics.com/speech-to-text/batch/output.md), [synchronous](https://docs.speechmatics.com/speech-to-text/batch/synchronous.md))
- **Errors:** `{"code": 400, "error": "Job rejected", "detail": "Job config JSON is invalid"}`; `401 {"code":401,"error":"Permission Denied"}`; `403 {"code":403,"error":"Invalid or missing license"}`; `404 {"code":404,"error":"Job not found"}`; `410 {"code":410,"error":"File Expired","detail":"File deleted from the storage"}`; `429 {"code":429,"error":"Max concurrent running jobs exceeded"}`; `500 {"code":500,"error":"Internal Server Error"}`. ✅ ([create job](https://docs.speechmatics.com/api-ref/batch/create-a-new-job.md), [transcript](https://docs.speechmatics.com/api-ref/batch/get-the-transcript-for-a-transcription-job.md))

### 5.4 Gotchas

- Default model is `standard`, not `enhanced` — set `model` explicitly.
- `format` key in the wait response is literally `"json-v2"` (hyphen) and holds an object; `txt`/`srt` hold strings.
- `wait` only on SaaS cloud (not on-prem); `POST /jobs` has no default wait, GET endpoints do (~5 s).
- 7-day retention; jobs pinned to the region where created.
- `language: "auto"` requires the language-identification config, and Melia 1/Oak 1 reject `auto` (use `multi`).
- No headerless/raw audio in batch; only files whose type can be determined by data inspection.

---

## 6. Soniox (brief)

### 6.1 Flow — asynchronous only (no synchronous REST transcription)

Soniox's HTTP STT is a **two-step upload + create + poll** API; realtime is WebSocket (`stt-rt.soniox.com`). ✅ ([async transcription](https://docs.soniox.com/stt/async/async-transcription.mdx), [STT API overview](https://docs.soniox.com/api-reference/stt.mdx))

1. **Upload local file** — `POST https://api.soniox.com/v1/files`, `Authorization: Bearer <SONIOX_API_KEY>`, multipart `file` (binary; optional `client_reference_id`). `201` → `{"id": "<uuid>", "filename": "clip.wav", "size": 12345, "created_at": "..."}`. ✅ ([upload file](https://docs.soniox.com/api-reference/stt/files/upload_file.mdx))
2. **Create transcription** — `POST https://api.soniox.com/v1/transcriptions`, `Authorization: Bearer <key>`, `Content-Type: application/json`:

```json
{
  "model": "stt-async-v6",
  "file_id": "<uuid>",
  "language_hints": ["en"],
  "enable_speaker_diarization": false,
  "enable_language_identification": false,
  "client_reference_id": "hex-dictation"
}
```

   Or `"audio_url": "https://..."` instead of `file_id` (mutually exclusive). `201` → transcription object with `id`, `status: "queued"`, `model`, `filename`, `audio_duration_ms`, etc. ✅ ([create transcription](https://docs.soniox.com/api-reference/stt/transcriptions/create_transcription.mdx))
3. **Poll** — `GET https://api.soniox.com/v1/transcriptions/{id}` → `status` (API ref enum: `queued`, `processing`, `completed`, `error`; error-handling doc examples show `"failed"` for async job failures — **handle `completed`, `error`, and `failed` as terminal**; treat `downloading`/`transcribing` as in-progress, both mentioned in the error docs). Failure details: `error_type`, `error_message`; failed jobs are **not auto-retried**. ⚠️ ([get transcription](https://docs.soniox.com/api-reference/stt/transcriptions/get_transcription.mdx), [errors](https://docs.soniox.com/api-reference/errors.mdx))
4. **Fetch transcript** — `GET https://api.soniox.com/v1/transcriptions/{id}/transcript` → `{"id", "text", "tokens":[{text, start_ms, end_ms, confidence, speaker?, language?, is_audio_event?, translation_status?}]}`. Only available after `completed`; before that → `409 transcription_invalid_state`. ✅ ([get transcript](https://docs.soniox.com/api-reference/stt/transcriptions/get_transcription_transcript.mdx))
5. Optional cleanup: `DELETE /v1/transcriptions/{id}`, `DELETE /v1/files/{id}`. Files/transcriptions auto-delete after 30 days; manual deletion keeps under quotas. ✅

### 6.2 Auth, models, limits, languages, context

- **Auth:** `Authorization: Bearer <SONIOX_API_KEY>`; regional hosts (e.g. `api.eu.soniox.com`) for data residency. ✅ ([authentication](https://docs.soniox.com/guides/authentication.mdx))
- **Models:** **`stt-async-v6`** (active, async — **recommended default**), `stt-async-v5` (deprecated, retires 2027-02-01, after which it routes to v6), alias `stt-async-v4`→v5; realtime is `stt-rt-v6`/`stt-rt-v5`. ✅ ([models](https://docs.soniox.com/stt/models.mdx))
- **Formats:** `aac, aiff, amr, asf, flac, mp3, ogg, wav, webm, m4a, mp4` — auto-detected. **Duration:** 300 minutes (5 h) per file, fixed; **pending transcriptions ≤100**, **total ≤2,000**, total file storage 10 GB, ≤1,000 uploaded files (defaults; storage/count can be raised, duration cannot). Size-per-file limit not specified in the pages fetched. ✅/❓ ([limits & quotas](https://docs.soniox.com/stt/async/limits-and-quotas.mdx))
- **Language:** `language_hints` (≤100 BCP-47-ish codes; omitted = auto-detect), `language_hints_strict`, `enable_language_identification` (per-token `language`). 60+ languages. ✅
- **Context/vocabulary:** `context` may be a structured object `{general:[{key,value}], text, terms:[...], translation_terms:[...]}` or a plain string; `terms` is the vocabulary bias list. `client_reference_id` for tracking. ✅ ([create transcription](https://docs.soniox.com/api-reference/stt/transcriptions/create_transcription.mdx))
- **Errors (REST):** `{"status_code": 401, "error_type": "unauthenticated", "message": "...", "validation_errors": [], "request_id": "...", "more_info": "..."}`. `error_type` taxonomy: `invalid_request` (400), `unauthenticated` (401), `permission_denied` (403), `file_not_found`/`transcription_not_found` (404), `transcription_invalid_state` (409), `limit_exceeded` (429), `organization_balance_exhausted`/budget exhausted (402), `model_not_available` (400), `invalid_audio_file` (400), `internal_error` (500). Branch on `error_type`, not `message`. ✅ ([errors](https://docs.soniox.com/api-reference/errors.mdx))
- **Gotchas:** no synchronous endpoint (expect ~1 s+ polling latency); delete file only after transcription reaches terminal state (else `file_not_found`); `status` naming inconsistency (`error` vs `failed`) between API ref and error docs; `stt-async-v5` retires 2027-02-01.

---

## 7. Cartesia (brief)

### 7.1 Endpoint, auth, request encoding

Batch STT is a **single synchronous multipart request**; realtime is WebSocket (`ink-2`, `ink-preview`). ✅ ([Batch STT reference](https://docs.cartesia.ai/api-reference/stt/transcribe.md), [compare endpoints](https://docs.cartesia.ai/use-the-api/stt/compare-endpoints.md))

```http
POST https://api.cartesia.ai/stt
Authorization: Bearer <CARTESIA_API_KEY>
Cartesia-Version: 2026-08-14
Content-Type: multipart/form-data

file=@clip.wav
model=ink-whisper
language=en
timestamp_granularities[]=word
```

- **Auth:** API key `Authorization: Bearer sk_car_...` (also accepts `X-Api-Key`; header names case-insensitive) or short-lived access token `Authorization: Bearer <JWT>`. ✅ ([auth](https://docs.cartesia.ai/get-started/authenticate-your-client-applications.md), [conventions](https://docs.cartesia.ai/use-the-api/api-conventions.md))
- **`Cartesia-Version` header is required** (the OpenAPI enum currently lists only `2026-08-14`; the conventions page says to send the date you tested the integration). ✅
- **Multipart fields:** `file` (binary, required; server splits long files itself), `model` (required; enum `ink-whisper` only for batch), `language` (default `en`; ~95-language enum), `timestamp_granularities[]` (`word` only). Optional query params `encoding` + `sample_rate` are needed only for raw headerless PCM (encoding enum: `pcm_s16le`, `pcm_s32le`, `pcm_f16le`, `pcm_f32le`, `pcm_mulaw`, `pcm_alaw`; sample rate 8000–48000). ✅
- **OpenAI-compatible alternative:** `POST https://api.cartesia.ai/audio/transcriptions` — same multipart params (`file`, `model=ink-whisper`, `language`, `timestamp_granularities`), same JSON response; no `prompt`, `temperature`, or `response_format`. Base URL for OpenAI SDKs: `https://api.cartesia.ai`. ✅ ([OpenAI migration](https://docs.cartesia.ai/use-the-api/stt/migrate-from-openai-speech-to-text.md))

### 7.2 Models / formats / response / errors

- **Model:** `ink-whisper` (snapshot `ink-whisper-2025-06-04`), "most affordable speech-to-text model"; ~95 languages. Batch supports **only** `ink-whisper`. Realtime `ink-2` (5 languages) / `ink-preview` (44 languages) are not available on `/stt`. ✅ ([older models](https://docs.cartesia.ai/build-with-cartesia/stt/older-models.md), [compare endpoints](https://docs.cartesia.ai/use-the-api/stt/compare-endpoints.md))
- **Formats:** `flac, m4a, mp3, mp4, mpeg, mpga, oga, ogg, wav, webm`; "transcribes an audio file of any length" (no numeric max documented; `file_too_large` error code exists). Compression of raw PCM container auto-decoded when `encoding` omitted. ✅/❓ ([transcribe reference](https://docs.cartesia.ai/api-reference/stt/transcribe.md))
- **Language gotcha:** `language` defaults to `en`, and **if omitted, speech in other languages can come back translated into English**. There is no detected-language field; response `language` echoes the specified language. ✅
- **Response `200`:** `{"type":"transcript","request_id":"...","text":"...","language":"en","duration":12.34,"words":[{"word":"Hi","start":0.0,"end":0.3}]}` — `text` is always the complete transcript; `duration` in **seconds**; `words` included only when `timestamp_granularities[]=word` (seconds). ✅
- **Errors (Cartesia-Version ≥ 2026-03-01):** `{"error_code":"...","title":"...","message":"...","request_id":"...","doc_url?":"..."}`; codes include `quota_exceeded`, `concurrency_limited`, `model_not_found`, `language_not_supported`, `file_too_large`, `unsupported_audio_format`, `plan_upgrade_required`. Older versions return plain text `Title: Message`. ✅ ([API errors](https://docs.cartesia.ai/use-the-api/api-errors.md))

### 7.3 Gotchas

- `Cartesia-Version` is mandatory; without it you may hit legacy plain-text errors.
- Batch = `ink-whisper` only; don't send `ink-2`/`ink-preview` to `/stt`.
- Omitting `language` defaults to English and may translate non-English speech → always send the language when known, or test explicit `en`.
- `timestamp_granularities[]=word` is opt-in; without it there is no `words[]`.
- Raw PCM requires both `encoding` query param and `file` upload; container WAV needs neither.

---

## 8. Rev AI (brief)

### 8.1 Flow — asynchronous jobs

Base: `https://api.rev.ai/speechtotext/v1`; auth **`Authorization: Bearer <REVAI_ACCESS_TOKEN>`**. ✅ ([get started](https://docs.rev.ai/api/asynchronous/get-started.md), [reference](https://docs.rev.ai/api/asynchronous/reference.md))

1. **Submit job** — `POST /jobs`:
   - **JSON** (preferred): `{"source_config":{"url":"https://...","auth_headers":{"Authorization":"Bearer <token>"}?},"language":"en","metadata":"...","notification_config":{...}?}`; or
   - **multipart/form-data** with the local file in field **`media`** (confirmed in the PHP sample: `'multipart' => [['name' => 'media','contents' => fopen($file,'r')]]`). ✅ ([files](https://docs.rev.ai/api/asynchronous/files.md), [code samples](https://docs.rev.ai/api/asynchronous/code-samples.md))
   - Response `200`: `{"id":"Umx5c6F7pH7r","created_on":"...","status":"in_progress","type":"async","language":"en","name":"...","duration_seconds":...,"metadata":...}`. ✅
2. **Poll** — `GET /jobs/{id}`: `status` ∈ **`in_progress` | `transcribed` | `failed`**. On failure read `failure` (enum: `internal_processing`, `download_failure`, `duration_exceeded`, `duration_too_short`, `invalid_media`, `empty_media`, `transcription`, `insufficient_balance`, `invoicing_limit_exceeded`, `custom_vocabulary`) and `failure_detail` (human string). Polling is discouraged in production; use `notification_config` webhooks. ✅ ([get job](https://docs.rev.ai/api/asynchronous/reference/jobs/getjobbyid.md), [get started](https://docs.rev.ai/api/asynchronous/get-started.md))
3. **Fetch transcript** — `GET /jobs/{id}/transcript` with `Accept: application/vnd.rev.transcript.v1.0+json` (default JSON) or `Accept: text/plain`. JSON is `{"monologues":[{"speaker":1,"elements":[{"type":"text","value":"Hi","ts":0.27,"end_ts":0.32,"confidence":1},{"type":"punct","value":","},...]}]}`. Reconstruct text by concatenating `elements[].value` in order; `ts`/`end_ts` are **seconds** (centisecond precision) and only on text elements; `elements[].type` ∈ `text|punct|unknown`; `monologues[].speaker` integer, optional `speaker_info.{id,display_name}`. ✅ ([get transcript](https://docs.rev.ai/api/asynchronous/reference/transcripts/gettranscriptbyid.md))

### 8.2 Models and options

- `transcriber`: **`machine`** (default; routes to the **Reverb ASR** model — latest, **English only**, full feature parity with v1) or `human`. The `transcriber` option is **ignored for non-English** requests. There is **no model-version string** to pin (unlike other providers). ✅ ([transcribers](https://docs.rev.ai/api/asynchronous/transcribers.md), [submit](https://docs.rev.ai/api/asynchronous/reference/jobs/submittranscriptionjob.md))
- `language`: ISO-639-1 (exceptions: `en/es` multilingual, `en-us`, `en-gb`, `cmn` for Mandarin); one language per audio; ~58 languages listed. `enable_multilingual` enables codeswitch detection when `language` is auto. Whether omission means auto-detect is not spelled out in the fetched submit reference; treat as auto-detect with medium confidence and prefer setting `language` explicitly. ⚠️
- Other useful fields: `verbatim` (machine default **true**), `skip_diarization`, `skip_postprocessing`, `skip_punctuation`, `remove_disfluencies`, `remove_atmospherics`, `filter_profanity`, `speakers_count`/`speaker_channels_count` (en/es/fr only), `diarization_type` (`standard|premium`), `custom_vocabularies: [{phrases: [...]}]` (≤6,000 phrases; ≤12 words/phrase, ≤34 chars/word) or `custom_vocabulary_id`, `forced_alignment`, `notification_config`/`webhook`. ✅
- **Limits:** max duration **17 h** (Telugu 6 h); multipart `/jobs` uploads **≤2 GB**, concurrency 5; `source_config` URL/dashboard uploads **≤5 TB**; 10,000 submissions / 10 min, 500 processed / 10 min (excess queued). ✅ ([files](https://docs.rev.ai/api/asynchronous/files.md))
- **Errors:** RFC 7807 `application/problem+json`: `{"title","type"?,"status","detail"?,"parameters"?}`; 400 (invalid properties mapped in `parameters`), 401, 403, 413, etc. ✅ ([submit reference](https://docs.rev.ai/api/asynchronous/reference/jobs/submittranscriptionjob.md), [get transcript](https://docs.rev.ai/api/asynchronous/reference/transcripts/gettranscriptbyid.md))

### 8.3 Gotchas

- Async-only; one job per clip → network round trips (submit + poll/webhook + transcript) make Rev the slowest fit for 5–60 s dictation.
- Reverb ASR is **English-only**; non-English falls through to the older non-English path and `transcriber` is ignored.
- `verbatim` defaults to **true** for machine transcription (disfluencies included); set `remove_disfluencies: true` for clean dictation output.
- Transcript elements are split into `text` and `punct`; `ts`/`end_ts` exist only on `text`; reconstruct text by joining `value`s.
- Multipart field name is **`media`** (not `file`/`audio`).
- Auth token is obtained manually from the Rev AI "Access Token" page (max 2 active tokens); it is not an API-key string pattern.

---

## 9. Recommended adapter families

Grouping by wire protocol and call shape. "Short-clip fit" is for a 5–60 s mono WAV.

| Family | Providers | Transport & steps | Auth | Key request bits | Short-clip fit |
| --- | --- | --- | --- | --- | --- |
| **F1. Raw-body POST + query params** | Deepgram | 1 call: `POST /v1/listen?...`, body = raw audio bytes | `Authorization: Token <key>` (Bearer only for JWT) | All options in query; `Content-Type: audio/wav`; `model=nova-3` explicit | ★★★ simplest; one HTTP round trip |
| **F2. Single multipart sync** | ElevenLabs, AssemblyAI **Sync STT**, Cartesia (`/stt` or OpenAI-compatible `/audio/transcriptions`), Speechmatics (`POST /v2/jobs?wait=`) | 1 call: multipart `file`/`audio`/`data_file` + fields/`config`; Speechmatics relies on `wait` for sync | `xi-api-key`; `Authorization` raw or Bearer; `Bearer`; `Bearer` | Model + optional language/timestamps/vocab fields; AssemblyAI Sync needs `X-AAI-Model`; Cartesia needs `Cartesia-Version` | ★★★ one round trip (Speechmatics 201+`status`; may return `created` if wait elapses → fall back to `/jobs/{id}/transcript?wait=`) |
| **F3. JSON + base64/URI body (no multipart)** | Gemini (`generateContent`) | 1 call if inline base64 or external ≤15 MB URL; 2 steps (resumable Files upload) for larger files | `x-goog-api-key` (Bearer only for OAuth/GCS) | `contents[].parts[].fileData` or `.inlineData`; `generationConfig.audioTranscriptionConfig` | ★★★ inline is a single JSON call; upload only for >~15–20 MB |
| **F4. Upload + create + poll (or webhook)** | AssemblyAI Pre-recorded, Soniox, Rev AI, Speechmatics (without `wait`) | 2–3 calls: upload/remote URL → create → poll → fetch | AssemblyAI raw `authorization`; Soniox `Bearer`; Rev `Bearer`; Speechmatics `Bearer` | AssemblyAI `/v2/upload` → `/v2/transcript` → `GET /v2/transcript/{id}`; Soniox `/v1/files` → `/v1/transcriptions` → `/v1/transcriptions/{id}/transcript`; Rev `POST /jobs` (`source_config` or multipart `media`) → `GET /jobs/{id}` → `GET /jobs/{id}/transcript` | ★★ workable but 2–4 round trips + polling latency; best for longer audio or when the API is sync-only |

**Recommended default order for Hex's 5–60 s dictation clips** (implementation simplicity → one-call synchronous first):

1. **Deepgram** (F1) — raw WAV body, `nova-3`, `model` explicit; cheapest wire complexity and no upload step.
2. **AssemblyAI Sync STT** (F2) — one multipart call, `universal-3-6-pro`, `X-AAI-Model`, `text`+`words`/`confidence`; ideal for short clips; keep Pre-recorded STT as the long-audio adapter if needed later.
3. **ElevenLabs** (F2) — one multipart call, `scribe_v3`, `xi-api-key`; strong accuracy; includes word timings/spacings.
4. **Gemini `gemini-transcribe-1`** (F3) — one JSON call with inline base64 for our clip sizes, or Files API; dedicated ASR with word timestamps/diarization/custom vocabulary; `x-goog-api-key`.
5. **Speechmatics** (F2 via `wait`) — one multipart call with `wait=60&format=txt|json-v2`; `enhanced` explicit; handle `status:"created"` by retrying transcript fetch.
6. **Cartesia** (F2) — one multipart call, `ink-whisper` only; requires `Cartesia-Version`; send `language` explicitly.
7. **Soniox** (F4) — two-step async; include only if desired; no sync option.
8. **Rev AI** (F4) — async-only English-first; lowest priority for short dictation.

---

## 10. Implementation notes

### 10.1 Short-clip transport matrix

| Provider | Method | URL | Content-Type / body | Auth header | Text path | Word timing path & units |
| --- | --- | --- | --- | --- | --- | --- |
| Deepgram | `POST` | `https://api.deepgram.com/v1/listen?model=nova-3&smart_format=true&language=en` | `audio/wav`, raw bytes | `Authorization: Token <key>` | `results.channels[0].alternatives[0].transcript` | `.alternatives[0].words[].{word,punctuated_word,start,end}` — **seconds** |
| AssemblyAI Sync | `POST` | `https://sync.assemblyai.com/v1/transcribe` | multipart `audio` (`audio/wav`) + optional `config` JSON | `Authorization: <key>` (Bearer optional), `X-AAI-Model: universal-3-6-pro` | `text` | `words[].{text,start,end}` only with `config.timestamps=true` — **ms** |
| AssemblyAI Pre-recorded | `POST` upload, `POST` transcript, `GET` poll, `GET` transcript | `https://api.assemblyai.com/v2/upload`, `/v2/transcript`, `/v2/transcript/{id}` | raw octet-stream; JSON | `authorization: <key>` (no Bearer) | `text` (on completed transcript) | `words[].{text,start,end}` — **ms**; `audio_duration` — **seconds** |
| ElevenLabs | `POST` | `https://api.elevenlabs.io/v1/speech-to-text` | multipart `file` + `model_id` + fields | `xi-api-key: <key>` | `text` | `words[]` filter `type=="word"`, `.start/.end` — **seconds**; `audio_duration_secs` |
| Gemini (`gemini-transcribe-1`) | `POST` (after optional `POST /upload/v1beta/files`) | `https://generativelanguage.googleapis.com/v1beta/models/gemini-transcribe-1:generateContent` | JSON `contents[].parts[].inlineData\|fileData` + `generationConfig.audioTranscriptionConfig` | `x-goog-api-key: <key>` | join `candidates[0].content.parts[].audioTranscription.text` with `" "` | `...parts[].audioTranscription.words[].{word,startOffset,endOffset}` — strings like `"0.100s"`; no duration field |
| Speechmatics | `POST` with `?wait=60&format=txt` (or `json-v2`) | `https://eu1.asr.api.speechmatics.com/v2/jobs/` | multipart `data_file` + `config` JSON string | `Authorization: Bearer <key>` | `txt` (string) or join `json-v2.results[].alternatives[0].content`; fallback `GET /v2/jobs/{id}/transcript?wait=30&format=txt` | `json-v2.results[]` `start_time`/`end_time` (seconds), `type` `word`/`punctuation` |
| Soniox | `POST` files → `POST` transcriptions → `GET` poll → `GET` transcript | `https://api.soniox.com/v1/files`, `/v1/transcriptions`, `/v1/transcriptions/{id}`, `/v1/transcriptions/{id}/transcript` | multipart `file`; JSON `{model,file_id}` | `Authorization: Bearer <key>` | `text` | `tokens[].{text,start_ms,end_ms,confidence}` — **ms** |
| Cartesia | `POST` | `https://api.cartesia.ai/stt` (or `/audio/transcriptions`) | multipart `file` + `model=ink-whisper` (+ `language`) | `Authorization: Bearer <key>` + `Cartesia-Version: 2026-08-14` | `text` | `words[].{word,start,end}` only with `timestamp_granularities[]=word` — **seconds**; `duration` seconds |
| Rev AI | `POST` jobs → `GET` poll → `GET` transcript | `https://api.rev.ai/speechtotext/v1/jobs`, `/jobs/{id}`, `/jobs/{id}/transcript` | multipart `media` (or JSON `source_config`) | `Authorization: Bearer <token>` | join `monologues[].elements[].value` (or `Accept: text/plain`) | `elements[].{ts,end_ts}` on `text` elements — **seconds** |

### 10.2 Language parameter map

| Provider | Auto | Explicit | Format / notes |
| --- | --- | --- | --- |
| Gemini | omit `languageCodes` or `[]` | `audioTranscriptionConfig.languageCodes: ["en-US"]` | BCP-47; 93 languages; auto handles code-switching |
| Deepgram | `detect_language=true` (extra cost? not stated) | `language=en-US` | BCP-47; default `en`; Nova-3 `language=multi` + `language_hint` for multilingual |
| AssemblyAI pre-recorded | default (when `language_code` omitted) / `language_detection: true` | `language_code: "en"` (or `en_au`,`en_uk`,`en_us`) | `language_codes: [...]` for code-switching; `language_detection` and `language_code` mutually exclusive |
| AssemblyAI Sync | omit `language_codes` | `config.language_codes: ["en"]` | ISO 639-1 list, 34 codes; `en_au`/`en_uk` supported |
| ElevenLabs | omit `language_code` (auto) | `language_code: "en"` or `"eng"` | ISO-639-1 or -3; response code may be 2- or 3-letter |
| Speechmatics | `language: "auto"` (+ language ID config; Batch only) | `transcription_config.language: "en"` | ISO-639-1; `multi` for `melia-1`/`oak-1`; bilingual packs |
| Soniox | omit `language_hints` | `language_hints: ["en"]` | list ≤100; `language_hints_strict`; `enable_language_identification` for per-token |
| Cartesia | no auto-detection on `/stt` | `language: "en"` | default is `en`; omitting may translate non-English into English! |
| Rev AI | `enable_multilingual` when auto (not fully documented) | `language: "en"` | ISO-639-1 (+ `en-us`,`en-gb`,`cmn`,`en/es`); one per job |

### 10.3 Vocabulary / prompt / context map

| Provider | Prompt/context | Vocabulary bias | Limits |
| --- | --- | --- | --- |
| Gemini Transcribe 1 | `mode: "SMART"` + `sourceText` (edit/rewrite) | `customVocabulary: [...]` | 1,000 terms; `SMART` incompatible with timestamps/diarization |
| Gemini general model | free-text prompt (+ `systemInstruction`, `responseSchema`) | prompt | model token limits |
| Deepgram | `dictation=true` (dictation formatting mode) | `keyterm` (Nova-3 only; repeat param) / `keywords` (legacy) | plain terms; no weights on Nova-3 |
| AssemblyAI pre-recorded | `prompt` (contextual description) | `keyterms_prompt: [...]` | prompt ≤~1,500 words (STT-3.7 only); 1,000 keyterms (STT-3.7) / 200 (Universal-2); ≤6 words/phrase |
| AssemblyAI Sync | `config.prompt` (per Sync prompting page) | Sync keyterms (see prompting page) | Sync limits per its docs |
| ElevenLabs | `transcript_edit` (rewrite instruction, +30%) | `keyterms: [...]` | 1,000 keyterms ≤50 chars ≤5 words (+20% surcharge); no general prompt |
| Speechmatics | — | `additional_vocab: [{content, sounds_like?}]` | ≤20,000 items |
| Soniox | `context: {general, text, terms, translation_terms}` or string | `context.terms` | context token limit (8,000 tokens per WS docs; async limit not fetched) |
| Cartesia | none (OpenAI `prompt` unsupported) | none on batch | — |
| Rev AI | none | `custom_vocabularies: [{phrases}]` or `custom_vocabulary_id` | ≤6,000 phrases; ≤12 words/phrase, ≤34 chars/word |

### 10.4 Default model IDs (send explicitly; never rely on server defaults)

| Provider | Default to send | Fallback / alternatives |
| --- | --- | --- |
| Gemini | `gemini-transcribe-1` | `gemini-3.5-transcribe`; general `gemini-helium` (prompt-based) |
| Deepgram | `nova-3` | `nova-3-general`, `nova-2` (broader language coverage), `enhanced` |
| AssemblyAI Sync | `universal-3-6-pro` (in `X-AAI-Model`) | — |
| AssemblyAI pre-recorded | `speech_models: ["assemblyai-stt-3-7"]` | `["assemblyai-stt-3-7","universal-2"]` for 99-language fallback; `["universal-2"]` |
| ElevenLabs | `scribe_v3` | `scribe_v2`, `scribe_v2_medical` |
| Speechmatics | `enhanced` | `standard` (speed), `melia-1`/`oak-1` + `language:"multi"` |
| Soniox | `stt-async-v6` | `stt-async-v5` (deprecated 2027-02-01) |
| Cartesia | `ink-whisper` | — (only batch model) |
| Rev AI | `transcriber: "machine"` (Reverb ASR, English only) | `"human"` (async human transcription) |

### 10.5 Error normalization

Suggested internal error classes and how to detect them:

- **Auth (non-retryable):** HTTP 401/403 on any provider; Gemini may initially return `401 UNAUTHENTICATED` for a just-created auth key (retry after ~1 min once).
- **Bad request / unsupported audio (non-retryable):** HTTP 400/415/422. Bodies: Deepgram `err_code`/`err_msg`; AssemblyAI pre-recorded `error`; AssemblyAI Sync RFC 9457 `title`; ElevenLabs `detail[]`; Speechmatics `{code,error,detail}`; Soniox `error_type`+`validation_errors`; Cartesia `error_code`/`title`/`message`; Rev problem+json `title`/`detail`; Gemini `error.status`/`error.message`.
- **Rate limit / capacity (retry with backoff; honor `Retry-After`):** 429 (all), 503/504. AssemblyAI Sync 503 `Capacity Exceeded`; Speechmatics 429 `Max concurrent running jobs exceeded`; Gemini `429 RESOURCE_EXHAUSTED`; Deepgram 429/504.
- **Payload too large (non-retryable without shrinking):** 413 (AssemblyAI Sync, Rev, Soniox file limits). ElevenLabs does not document a 413 (client-side 5 GB check recommended); Gemini returns 400 (`INVALID_ARGUMENT`) for oversized inline payloads; Deepgram 413 for oversized payloads per its generic error list. ⚠️
- **Async job failure (surfaced in body, not HTTP status):** AssemblyAI transcript `status:"error"` + `error`; Soniox transcription `status:"error"|"failed"` + `error_type`/`error_message`; Rev job `status:"failed"` + `failure`/`failure_detail`; Speechmatics `status:"rejected"` + `job.errors[]`.
- **Transcript "empty/not ready" state:** Speechmatics `status:"created"` (wait elapsed) → not an error, retry transcript; Speechmatics 404 `Job not found` before ready vs 404 after 7-day expiry; Soniox `409 transcription_invalid_state` before completed; Rev 409 before `transcribed`; ElevenLabs 404 for unknown transcript ID.

### 10.6 Polling / two-step best practices

- **AssemblyAI:** create returns quickly; poll `GET /v2/transcript/{id}` at 3 s intervals (samples), max 60 polls/min/transcript; prefer `webhook_url` in production. `queued` → `processing` → `completed|error`.
- **Soniox:** create → poll `GET /v1/transcriptions/{id}` (example polls every 1 s) → fetch `/transcript` only when `completed`; delete file + transcription afterwards.
- **Rev:** submit → poll `GET /jobs/{id}` (docs recommend webhooks instead of polling; samples suggest ~1 min wait for long files) → when `transcribed`, fetch `/transcript`; on `failed`, read `failure`/`failure_detail`.
- **Speechmatics:** prefer `POST /v2/jobs/?wait=<n>` for one-call behavior; if `status:"created"`, call `GET /v2/jobs/{id}/transcript?wait=<n>&format=...` and retry until 200; long-lived jobs can use `GET /v2/jobs/{id}` (default ~5 s wait) or notifications.
- **Gemini Files:** upload is synchronous and quick for clips; file remains valid 48 h so it can be reused; `gemini-transcribe-1` is synchronous (no polling).
- **Deepgram / ElevenLabs / AssemblyAI Sync / Cartesia:** synchronous; set HTTP client timeouts generously (e.g. 30–120 s) and handle 504/502.

### 10.7 Cross-cutting gotchas checklist

1. **Explicit model IDs everywhere** — Deepgram defaults to `base`, Speechmatics defaults to `standard`, AssemblyAI account-dependent default, ElevenLabs requires `model_id`, Cartesia requires `model`, Soniox requires `model`, Gemini requires the model in the URL.
2. **Auth header idioms differ:** `Token` (Deepgram), raw key (AssemblyAI pre-recorded), `Bearer` (Speechmatics, Soniox, Cartesia, Rev, AssemblyAI Sync optional, Gemini OpenAI-compat), `xi-api-key` (ElevenLabs), `x-goog-api-key` (Gemini REST).
3. **Time units differ per provider and even per field:** seconds (Deepgram words/metadata, ElevenLabs words/duration, Speechmatics, Cartesia, Rev); milliseconds (AssemblyAI words/utterances, Soniox tokens, AssemblyAI Sync `audio_duration_ms`); duration strings (Gemini `"0.100s"`). Normalize as early as possible.
4. **Whitespace handling:** Gemini Transcribe parts may lack trailing spaces (join with `" "`); ElevenLabs `words[]` includes `spacing`; Speechmatics `results[]` interleaves punctuation; Rev elements interleave `punct`.
5. **Base64 vs multipart:** Gemini is JSON-only; everyone else on this list uses multipart or raw bytes.
6. **`Content-Type` correctness:** Deepgram raw body vs JSON URL; AssemblyAI upload raw octet-stream; Speechmatics multipart `config` JSON string; Cartesia multipart.
7. **Privacy:** all of these are cloud APIs — the clip leaves the machine; no provider's response storage should be relied on (Deepgram stores nothing; others retain for days/30 days depending on product). Keep consistent with Hex's "never persist captured audio" rule; only send on explicit user action.
8. **Future churn:** AssemblyAI's pre-recorded surface changed materially in 2026 (`speech_models`, `speech_model` deprecated, default switch 2026-11-17) and now has a separate Sync product; Gemini's docs moved hosts and added dedicated Transcribe models; Soniox retired v5 on 2027-02-01; ElevenLabs Scribe v3 is current. Abstract provider-specific model/auth/parse code behind one `TranscriptionClient` trait and re-verify docs before each release.

---

## 11. Sources and verification log

All fetched 2026-12-21 (HTTP 200 unless noted). Redirects: `ai.google.dev/gemini-api/docs/*` → `https://aistudio.google.com`; `soniox.com/docs/*` → `https://docs.soniox.com`.

**Gemini**

- https://aistudio.google.com/llms.txt — doc index; Interactions vs generateContent; Transcribe pages.
- https://aistudio.google.com/docs/transcribe.md?generate-content=true — `gemini-transcribe-1` REST, config fields, output parsing, languages, formats, limitations.
- https://aistudio.google.com/docs/models/gemini-transcribe-1.md — model card, limits, pricing, migration from 3.5 Transcribe.
- https://aistudio.google.com/docs/audio.md?generate-content=true — general audio understanding, inline vs Files, formats, technical details (32 tokens/s, 9.5 h).
- https://aistudio.google.com/docs/files.md?generate-content=true — resumable upload, 2 GB/20 GB/48 h, URI interchangeability.
- https://aistudio.google.com/docs/file-input-methods.md?generate-content=true — 100 MB inline table, 15 MB URLs, 2 GB Files, GCS registration.
- https://aistudio.google.com/docs/openai.md — OpenAI-compatible base URL, `input_audio` chat example, no `/audio/transcriptions`.
- https://aistudio.google.com/docs/api-key.md — auth vs standard keys, 1 min activation, 401 retry note.
- https://aistudio.google.com/docs/latest-model.md — model IDs and audio-capable general models.
- https://aistudio.google.com/docs/api-errors.md — error codes/body shape (Interactions API).
- https://aistudio.google.com/docs/troubleshooting.md — retry guidance, parameter notes.
- https://aistudio.google.com/docs/rate-limits.md — `gemini-transcribe-1` RPM/TPM/RPD.
- https://aistudio.google.com/api-reference/generate-content.md?api-version=v1beta — `AudioTranscriptionConfig`, `AudioTranscription`/`WordInfo` response schema, `POST /v1beta/models/{model}:generateContent`.
- https://generativelanguage.googleapis.com/$discovery/rest?version=v1beta and `?version=v1` — REST method paths and `Status`/schema confirmation.

**Deepgram**

- https://developers.deepgram.com/docs/pre-recorded-audio.md — curl local/remote, header, results, limits.
- https://developers.deepgram.com/reference/speech-to-text/listen-pre-recorded.md — endpoint, query params, model enum, auth (Token/Bearer), response/error schemas.
- https://developers.deepgram.com/docs/models-languages-overview.md — model options, language lists, default `en`, Nova-3 multi, Whisper cloud.
- https://developers.deepgram.com/docs/supported-audio-formats.md — supported formats.
- https://developers.deepgram.com/docs/errors.md — error codes and body shapes.
- https://developers.deepgram.com/llms.txt — docs index.

**AssemblyAI**

- https://www.assemblyai.com/docs/pre-recorded-audio/getting-started/transcribe-an-audio-file.md — upload/create/poll curl + limits + units.
- https://www.assemblyai.com/docs/pre-recorded-audio/api-reference/files/upload.md — `/v2/upload` contract, 422 plain text, project-scoping warning.
- https://www.assemblyai.com/docs/pre-recorded-audio/api-reference/transcripts/submit.md — full params (`speech_models`, `prompt`, `keyterms_prompt`, language options, response fields, error schema).
- https://www.assemblyai.com/docs/pre-recorded-audio/select-the-speech-model.md — models, defaults, routing, `speech_model_used`.
- https://www.assemblyai.com/docs/pre-recorded-audio/check-transcript-status.md — statuses, polling limit.
- https://www.assemblyai.com/docs/pre-recorded-audio/prompting.md — prompt and keyterms semantics/limits.
- https://www.assemblyai.com/docs/pre-recorded-audio/supported-languages.md — STT-3.7 vs Universal-2 language lists.
- https://www.assemblyai.com/docs/errors.md — common errors, rate limits, status codes, Sync error table.
- https://www.assemblyai.com/docs/sync-stt/getting-started/transcribe-a-short-audio-file.md — Sync HTTP contract, multipart, headers, response, warm.
- https://www.assemblyai.com/docs/sync-stt/audio-requirements.md — Sync limits/formats/sample rates.
- https://www.assemblyai.com/docs/sync-stt/language-selection.md — Sync language codes.
- https://www.assemblyai.com/docs/llms.txt — docs index.

**ElevenLabs**

- https://elevenlabs.io/docs/api-reference/speech-to-text/convert.md — endpoint, fields, response models, 202.
- https://elevenlabs.io/docs/api-reference/speech-to-text/get.md — GET transcript path/shape.
- https://elevenlabs.io/docs/overview/capabilities/speech-to-text.md — formats, limits, FAQ, keyterms.
- https://elevenlabs.io/docs/overview/models.md — model table, concurrency, feature notes.
- https://elevenlabs.io/docs/eleven-api/guides/cookbooks/speech-to-text.md — `model_id="scribe_v3"` confirmation.
- https://elevenlabs.io/docs/changelog/2026/11/30.md — `scribe_v3_live`, `scribe_v1` → `scribe_v3` routing.
- https://elevenlabs.io/docs/api-reference/authentication.md — `xi-api-key`.
- https://elevenlabs.io/docs/api-reference/models/list.md — model list endpoint.
- https://elevenlabs.io/docs/llms.txt — docs index.

**Speechmatics**

- https://docs.speechmatics.com/speech-to-text/batch/synchronous.md — `wait`, status values, embedded formats, default wait.
- https://docs.speechmatics.com/api-ref/batch/create-a-new-job.md — POST /v2/jobs multipart, query params, response/error examples.
- https://docs.speechmatics.com/api-ref/batch/get-the-transcript-for-a-transcription-job.md — GET transcript, json-v2 schema/example.
- https://docs.speechmatics.com/speech-to-text/batch/quickstart.md — curl/SDK flow.
- https://docs.speechmatics.com/speech-to-text/batch/input.md — formats, config schema, `additional_vocab`, `fetch_data`.
- https://docs.speechmatics.com/speech-to-text/batch/limits.md — limits, retention.
- https://docs.speechmatics.com/speech-to-text/batch/output.md — job status values, transcript example/tracking.
- https://docs.speechmatics.com/speech-to-text/models.md — models, defaults.
- https://docs.speechmatics.com/speech-to-text/languages.md — language codes/packs/auto.
- https://docs.speechmatics.com/get-started/authentication.md — Bearer auth, regions.
- https://docs.speechmatics.com/llms.txt — docs index.

**Soniox**

- https://docs.soniox.com/stt/async/async-transcription.mdx — async flow/curl, formats, SDK examples.
- https://docs.soniox.com/stt/models.mdx — model IDs, v5 deprecation.
- https://docs.soniox.com/guides/authentication.mdx — Bearer auth, regional hosts.
- https://docs.soniox.com/api-reference/stt.mdx — endpoint list.
- https://docs.soniox.com/api-reference/stt/transcriptions/create_transcription.mdx — create request/response/errors.
- https://docs.soniox.com/api-reference/stt/transcriptions/get_transcription.mdx — poll shape/status enum.
- https://docs.soniox.com/api-reference/stt/transcriptions/get_transcription_transcript.mdx — transcript token schema.
- https://docs.soniox.com/api-reference/stt/files/upload_file.mdx — upload contract.
- https://docs.soniox.com/stt/async/limits-and-quotas.mdx — file/transcription limits.
- https://docs.soniox.com/api-reference/errors.mdx — error taxonomy and async-failure status wording.
- https://docs.soniox.com/llms.txt — docs index.

**Cartesia**

- https://docs.cartesia.ai/api-reference/stt/transcribe.md — `/stt` OpenAPI contract.
- https://docs.cartesia.ai/use-the-api/stt/compare-endpoints.md — batch model restriction.
- https://docs.cartesia.ai/build-with-cartesia/stt/older-models.md — `ink-whisper` details.
- https://docs.cartesia.ai/use-the-api/stt/migrate-from-openai-speech-to-text.md — `/audio/transcriptions` compatibility.
- https://docs.cartesia.ai/use-the-api/api-conventions.md and https://docs.cartesia.ai/use-the-api/api-errors.md — version header, auth, error shapes.
- https://docs.cartesia.ai/get-started/authenticate-your-client-applications.md — auth headers/tokens.
- https://docs.cartesia.ai/llms.txt and https://docs.cartesia.ai/_llms/en/api.txt — indexes.

**Rev AI**

- https://docs.rev.ai/api/asynchronous/get-started.md — submit/poll/transcript flow.
- https://docs.rev.ai/api/asynchronous/reference/jobs/submittranscriptionjob.md — submit fields/response/errors.
- https://docs.rev.ai/api/asynchronous/reference/jobs/getjobbyid.md — status/failure enums.
- https://docs.rev.ai/api/asynchronous/reference/transcripts/gettranscriptbyid.md — transcript JSON schema.
- https://docs.rev.ai/api/asynchronous/transcribers.md — models/verbatim human options.
- https://docs.rev.ai/api/asynchronous/files.md — JSON vs multipart, limits.
- https://docs.rev.ai/api/asynchronous/code-samples.md — multipart field name `media`.
- https://docs.rev.ai/llms.txt — docs index.

**Documented uncertainties (summary)**

- Gemini: inline size limit conflict (20 MB audio guide vs 100 MB comparison table); `generateContent` error envelope not shown verbatim in current docs (standard Google `{error:{code,message,status}}` assumed); `v1beta` requirement for `gemini-transcribe-1` inferred from all official examples; no `duration` field; no OpenAI `/audio/transcriptions` documented.
- AssemblyAI: language list says "32 languages" but enumerates 35 codes; `speech_model_used` behavior for mixed fallback lists.
- ElevenLabs: models table omits `scribe_v3` row while cookbook/changelog use `scribe_v3`; response `language_code` examples 2- vs 3-letter.
- Speechmatics: `language` not schema-required but always present in examples; job status naming differs between wait response (`created`) and GET (`running`).
- Soniox: `status` enum (`error`) vs async-failure docs (`failed`); per-file size limit not stated in fetched pages.
- Cartesia: numeric max duration/size not stated ("any length"); only `file_too_large` error code.
- Rev: whether omitting `language` triggers auto-detection is not explicit in the fetched submit reference.
