# Integration map: hybrid cloud transcription for Hexternal

Read-only investigation of `/home/valentint/Documents/Hexternal` (shallow clone of
`anomalyco/hex`) for adding a provider mode beside the existing local speech
model. All `path:line` references are to the current working tree; line numbers
move as code changes. Nothing in `src/` was modified for this map.

> **Note on in-progress work.** While this map was being written, another
> teammate started `src/cloud/` (untracked at time of writing). The map below
> aligns with what now exists there:
> - `cloud/audio.rs` — 16 kHz mono WAV and base64 encoders;
> - `cloud/secrets.rs` — provider keys **out of** `settings.json` in an
>   owner-only `<support>/providers.json` (`secrets::key`/`set_key`,
>   `OPENAI_API_KEY`-style env fallbacks + `HEXTERNAL_<PROVIDER>_API_KEY`);
> - `cloud/catalog.rs` — `ProviderId` (11 providers: OpenAI, Gemini, xAI,
>   Mistral, Groq, Deepgram, AssemblyAI, ElevenLabs, Together, OpenRouter,
>   Custom), `ProviderInfo` (base URL, default/known models, key env names),
>   `ProviderSettings { active, models, custom_base_url, custom_model }`
>   (`catalog.rs:290-380`), and `label_for` (`"OpenAI · gpt-transcribe"`);
> - `cloud/http.rs` — `net::agent`-based JSON/multipart requests, bounded
>   responses, key redaction, timeouts;
> - `cloud/providers.rs` — per-wire adapters taking `ProviderRequest` and
>   returning `CloudResult`; `cloud/result.rs` — `CloudResult::{heard,transcript,
>   has_timings_for}`.
> Still to come: `src/cloud/mod.rs` (runtime snapshot + `transcribe`/dispatch),
> `src/cloud/gemini.rs` (referenced by `providers.rs`), and `hex provider test`
> (hinted in `audio.rs`). The recommended settings shape below is therefore
> `cloud::catalog::ProviderSettings`, not a new struct.

## 0. Recommended architecture at a glance

1. **Keep local mode byte-for-byte untouched.** `providers.active` defaults to
   local (absent field = local). Every new branch is guarded by
   `crate::cloud::active()` being `Some(...)`; the existing local code runs
   unchanged when it is `None`.
2. **Branch at callers, not inside `TranscriptionEngine`.** The engine is built
   around one owned local `Model` and has streaming, pause chunks, model swaps,
   and the single-model-owner invariant baked into its command loop. Putting a
   network client inside its worker would either block dictation/local streams
   or require a second model-slot abstraction. Instead:
   - Add one small **additive** helper in `src/transcription/engine.rs` that
     creates a detached cloud job returning the existing `PendingTranscript`
     (so `Job.transcript` and dictation output workers do not change type), or
     alternatively introduce a `PendingDictation` enum. The additive helper is
     the smaller diff.
   - In provider mode, keep the listener's engine **parked and unused**
     (`TranscriptionEngine::start_parked`, `engine.rs:477`) and make sure no
     local-only path (`begin_stream`, `begin_pause_chunks`, model swap/reload,
     `/dictations` finish, Annotate word chunks, `/streams`) triggers a model
     load.
3. **Provider dispatch points** (all five listed in the task):

| Path | Where to branch | Why there |
|---|---|---|
| Shortcut dictation finish (Linux/Windows) | `src/linux/dictation/finish.rs:153 queue_clip`, `src/windows/dictation/finish.rs:143 queue_clip` | Both shortcut and salvage paths funnel through `queue_clip`; the clip's samples and language are already there (`finish.rs:156-176`). |
| `/dictations` service capture finish | `src/linux/dictation.rs:767` and `src/windows/dictation.rs:645-659` | These call `engine.finish(...)` directly, bypassing `queue_clip`. |
| `/transcriptions` + `TranscriptionService` | `src/local_api.rs:1160-1163` readiness; `src/transcription/service.rs:496 transcribe` / `:380 prepare` | One service worker already serializes clips, admits audio, carries cancellation/timings and backs `/transcriptions`, `hex transcribe`, history retranscribe, and `drop_transcribe`. Branching inside the service covers most of them at once. |
| History "Transcribe again" | `src/history/recordings.rs:188 retranscribe` (and its UI, `src/rune_ui/history.rs:572-675`) | It currently chooses only installed local models; provider mode needs either a provider entry or a forced-provider path. |
| Meetings | `src/meeting/transcript.rs:677 ChunkModel::transcribe_audible` | Single choke point for rolling, final, import, recovery, and transcribe-again chunks. |
| Startup / readiness | One new `transcription_ready` helper used by Linux `app.rs:796`, Windows `app.rs:604`, `desktop/onboarding.rs:1177-1216`, `control/host.rs:601`, Rune picker/onboarding/General, and meeting gates. | Today "no local model installed" stops the listener and onboarding tries to download one. Provider readiness has to satisfy the same predicates without touching local-model semantics. |

4. **Startup with no local model**: provider-ready counts as setup/listener
   ready; `listener::run` skips `LocalTranscriber::load`, creates a parked
   engine with the saved selection (never loaded), suppresses local streaming,
   and transcribes finished clips in the cloud. This avoids duplicating the
   capture/queue/output state machines.
5. **`/streams` v1**: disable in provider mode (503 `engine-unavailable` or a
   dedicated code). The existing streaming path is deeply tied to local
   live/partial/yielding engine mechanics. A later, clean option is a
   `CloudEngine` implementing the small `transcription::stream::Engine` trait
   (`src/transcription/stream.rs:107-120`), transcribing each ~25 s window
   offline in the cloud with no partials; the route already abstracts the
   engine as `EngineSource` (`local_api.rs:334-340`).
6. **Keys live outside AppSettings** (matching `cloud/secrets.rs`):
   `AppSettings.providers` holds only `active` and per-provider model/base-url
   choices; keys are in `providers.json` (owner-only) or env. This avoids
   leaking keys through `hex settings get/list` and non-private `settings.json`
   writes (`src/app_settings/persistence.rs:475` uses `durable::write`, while
   `durable::write_private` is the 0600 writer).

---

## 1. Linux and Windows dictation lifecycle

### 1.1 Engine and local model ownership

- `TranscriptionEngine::start` / `start_parked`: `src/transcription/engine.rs:467-483`.
  `start_parked` keeps no model but seeds streaming capability from the model
  definition; it reloads on the first command that needs the model
  (`reload_if_parked`, `engine.rs:990`; worker `model()`, `engine.rs:1292`).
- `Command::Finish` / `Command::Foreground` → `run_offline`/`offline`
  (`engine.rs:1188-1232`, `:1311`, `:1482`): `offline()` *requires*
  `self.model()` and fails with "the speech model could not be reloaded" if the
  local model cannot load. **Therefore a provider `Offline` closure alone is
  not enough**: the engine still tries to load a local model before invoking
  it. This is the main reason not to route cloud work through `finish`/
  `foreground`.
- `Transcribed { model: Option<TranscriptionModelId>, text, language,
  ocr_prompt, source, finish_ms }`: `engine.rs:282-292`. `model` is
  `Option`, so cloud can return `None` without a type change; `Source` is
  `Stream | Chunked | Offline | Fallback` (`:295-310`), cloud should report
  `Source::Offline`.
- `PendingTranscript::wait` (`:405`) enforces stream/job deadlines and returns
  `Result<Transcribed, String>`.
- `share()` (`:925`) registers the engine in `SHARED` for `/streams`,
  meetings, `/transcriptions` shared-model fast paths, and `history::dictation_model`.
- Engine swap/reload paths: Linux `src/linux/dictation.rs:588-596`; Windows
  `src/windows/dictation.rs:491-500`; both call `engine.reload` and
  `TranscriptionEngine::start(next)` from the listener loop. These must be
  skipped in provider mode, or they will load a local model.

### 1.2 Linux host

- Process startup: `src/linux/app.rs:478-501`.
  - `AppSettings::load_for_launch()` (`:479`), `initialize_backends()` (`:481`),
    `LocalApi::start_for_app` (`:483`), `LinuxDesktopHost::new` (`:488`),
    `if enable_on_launch { host.start() }` (`:500-501`).
- `LinuxDesktopHost::start` (`app.rs:782`):
  - `!settings_valid` → `CouldNotEnable` (`:788-793`).
  - `!onboarding::model_ready(&settings.transcription)` → `check_selected_model()`;
    if that returns false, `status = ModelRequired` and no listener starts
    (`:796-801`). **This is the "no local model installed" gate.**
  - Otherwise spawns `linux::dictation::run` with an optional prepared
    transcriber (`:806-836`) and sets `Enabling`.
- `check_selected_model` (`src/linux/app/model.rs:260-274`): only checks a file
  that is present but not yet verified (`needs_check`); an absent file returns
  false, hence `ModelRequired`.
- `prepare_transcription` (`app/model.rs:38`) → `request_transcription`
  (`:52`) → `start_transcription` (`:112`): one worker per preparation;
  `verify_installed` or `download_with_stage_progress`, then
  `LocalTranscriber::load(&selection)` (`:136-138`). `checking` only for
  installed-only non-automatic Enable checks (`:159`).
- `refresh` (`app.rs:917`): polls the finished preparation; on success saves
  the choice via `save_with`/`remember_transcription` (`:955-976`), updates a
  running listener through `ListenerUpdate::Transcriber` + `Settings`
  (`:980-990`), or sets `transcription_error`/`ModelRequired` on failure
  (`:997-1003`); otherwise stores `prepared_transcriber` and starts listening
  (`:1004-1006`). Also polls `reload_changed_settings` every 2 s
  (`:930-934`), `reload_changed_settings` at `:732`.
- `adopt_settings` (`app.rs:1134`): applies settings the window or CLI saved;
  running listener receives `ListenerUpdate::Settings(Box<AppSettings>)`
  (`:1158-1161`).
- Listener `linux::dictation::run` (`src/linux/dictation.rs:153-186`):
  - prepared transcriber > `unload_idle` (parked) > `LocalTranscriber::load`
    (`:166-176`).
  - `TranscriptionEngine::start`/`start_parked` (`:180-184`), `engine.share()`
    (`:186`).
- Capture streaming:
  - `stream_when_due` (`src/linux/dictation_helpers.rs:159-167`) calls
    `capture.begin_stream(engine)` once the hold counts or Toggle.
  - `start_capture` (`dictation_helpers.rs:112`) starts the capture; no engine
    touch.
  - `DictationCapture::begin_stream` (`src/dictation.rs:1376-1435`):
    `engine.prewarm()` (`:1393`), `engine.begin_ignoring_head`
    (`:1408`), fallback `engine.begin_pause_chunks` (`:1424`), then
    `feed_stream`.
- Finish:
  - `src/linux/dictation.rs:670-706` calls `submit_capture`
    (`src/linux/dictation/finish.rs:41`).
  - `finish_with_tail` → `Finish::Transcribe(clip)` → `queue_clip`
    (`finish.rs:153-190`): language comes from `engine.held_selection()` else
    `transcription_selection()` (`:164-167`), `Recording::keep(&samples)`,
    then `engine.finish_with_ocr(stream, pause_chunks, samples, job.ocr)`
    (`:176`) and sends an `OutputJob::Dictation` to the output worker.
  - Output worker: `linux/dictation.rs:291` `job.transcript.wait()`, then
    `context.transcription_model = transcribed.model` (`:365`) and
    `context.heard_language = transcribed.language` (`:366`).
  - Salvage on mic loss: `linux/dictation.rs:1354` → `salvage_capture`
    (`finish.rs:116`) → same `queue_clip`.
- `/dictations` service capture: `linux/dictation.rs:741-782`; on
  `Effect::Finish` it calls `engine.finish(clip...)` at `:767` and waits on the
  transcript in a helper thread (`:770-778`).
- Annotate word chunks: `src/capture_host/words.rs:376-425` calls
  `engine.foreground(samples, offline)`; audio capture/sharing is wired at
  `linux/dictation.rs:597-604` and `capture_host::use_engine`. Provider mode
  needs a guard here or local model fallback, otherwise Annotate triggers a
  local load.

### 1.3 Windows host

- Runtime/host creation: `src/windows/app.rs:226`; auto-start only when
  `enable_on_launch && setup_done()` (`:305-312`), otherwise
  `listen_after_setup = true`. `setup_done` (`:332-335`) is
  `onboarding::status(&settings.transcription).ready() || completion_recorded()`.
- Request handling: `handle` (`app.rs:338-379`): `ChooseModel` → `choose_model`
  (`:455-462`) → `start_preparation(selection, false)` (`:464-471`);
  `CancelModel`; `ReloadSettings` → `reload_settings` (`:381-386`) →
  `settings.refreshed()` → `apply_settings`.
- `start` (`app.rs:630-699`):
  - `runtime_selection()` and `!model_ready()` (`:632-647`): if the current
    preparation is for this model → `Enabling`; else `check_selected_model()`
    or `ModelRequired`. **This is Windows' no-local-model gate.**
  - Spawns `windows::dictation::run` with the selection and config
    (`:651-690`).
- `model_ready` (`:604-606`) → `onboarding::model_ready(runtime_selection())`.
  `check_selected_model` (`:613-628`) sets `checking = true` and
  `start_preparation(selection, true)`.
- `apply_settings` (`:754-808`): updates in-place listener; if no listener and
  model changed while `listen_when_ready`, calls `start()` (`:803-806`).
- `refresh` (`:866-...`): polls `preparation.poll()`; on success commits
  `candidate.remember_transcription(selection)` + `settings.update` +
  `apply_settings` (`:879-901`), handles automatic switches, sets
  `ModelRequired` if a check did not make the model ready (`:905-910`), starts
  once ready (`:942-944`), starts after setup (`:951-954`), reloads external
  settings every 2 s (`:957-962`).
- Generic preparation worker: `src/transcription/preparation.rs:18-60` state,
  `:97-119` `is_active`/`poll`, `:218-254` `prepare_selection` (verify/download
  then, on macOS only, warm; Windows and Linux load in the listener).
- Listener `windows::dictation::run` (`src/windows/dictation.rs:243`):
  - transcriber skipped only when `unload_idle`; otherwise
    `LocalTranscriber::load(selection)` (`:250-256`); provider mode must skip
    this too.
  - engine `start`/`start_parked` (`:305-308`), `engine.share()` (`:309`).
- Capture streaming: `begin_stream` at `src/windows/dictation.rs:1069` and
  `:1090`; guard these in provider mode.
- Finish: `submit_capture` (`windows/dictation.rs:564`) →
  `windows/dictation/finish.rs:17`; `salvage_capture` (`:1163`); both →
  `queue_clip` (`finish.rs:143-184`), identical shape to Linux with
  `engine.finish_with_ocr` at `:167`.
- `/dictations` finish: `windows/dictation.rs:645-659` calls `engine.finish`.
- Output worker: `windows/dictation/output.rs:93-110`.

### 1.4 Where "history model" comes from

- `history::dictation_model()` (`src/history.rs:252-261`):
  `TranscriptionEngine::shared().and_then(|e| e.held_selection())`, else
  `app_settings::transcription_selection().1`, then
  `models::definition(selection.model).name`.
- Used by `dictation/modes/output.rs:455` (`HistoryDraft.model`) for every
  successful dictation, which is why provider mode must override this label
  (otherwise History records the local model while the cloud provider
  transcribes).
- Also surfaces in `hex status`/`ModelReport` (`src/control.rs:879-920`) and
  `StatusReport` (`:738-759`), built by `control/host.rs:590-680`.

---

## 2. Local API

### 2.1 `POST /transcriptions`

- Route: `src/local_api.rs:1003-1006`.
- `transcription_action` (`local_api.rs:1125-1175`):
  - Gating (`process`, `timestamps`) `:1131-1148`; content type, length,
    max bytes `:1149-1158`.
  - Query parsing `transcription_selection` (`:1279-1286`) → `validate_selection`
    (`:1287-1295`) — `model` is **required** (`query.model.ok_or("unknown-model")`),
    `language` defaults to `TranscriptionSelection::default().language`.
  - **Local readiness gate**: `readiness::is_ready(&definition, &language)` →
    `409 model-not-ready` at `local_api.rs:1160-1163`.
  - Admission `transcription.admit_audio()` (`:1164-1166`), then
    `RequestAction::Transcribe` (`:1167-1174`, enum at `:1373-1382`).
- Worker dispatch: `RequestAction::Transcribe` at `local_api.rs:852-875`, calling
  `transcribe_audio` with `Admitted` (`transcriptions.rs:24-29`).
- `transcribe_audio` (`src/local_api/transcriptions.rs:31-109`):
  - reads bounded body (`:44-58`), decodes WAV via
    `service::AudioClip::decode_wav` (`:58-75`), then
    `transcription.transcribe(selection, clip, admission, timings)` (`:79`)
    and polls `job.wait_timeout(TRANSCRIPTION_POLL_INTERVAL)` (`:81-99`),
    attaching timestamps (`:85`) and `process=global` (`:87-93`).
  - Error mapping `transcription_error` (`:111-136`) to HTTP codes:
    `QueueFull`→429, `Unavailable`→503, `Cancelled`→409, `Model`→500
    `model-load-failed`, `Inference`→500 `transcription-failed`,
    `Timestamps`→422.
- For provider mode, minimal changes:
  1. In `transcription_action`, when provider is active and configured:
     - skip the local `readiness::is_ready` gate (or replace with a provider
       readiness check returning a clear code such as `409 provider-not-ready`);
     - accept requests as today (`model`/`language` still parsed) but treat
       `model` as provider model or ignored/validated against the active
       provider; `hex transcribe`/SDK clients currently always send a local
       catalog model id, so either keep accepting it as informational or update
       `hex transcribe` and document a new `model=<provider-model>` form. The
       least breaking v1 is: provider active → use the provider's selected
       model regardless of the `model` query, and optionally accept
       `provider/model` style; add a provider-ready validation code.
  2. Keep `Admitted`/`RequestAction::Transcribe` shape if the service handles
     the cloud branch (recommended). The connection worker still waits on a
     `TranscriptionJob`, exactly as today.

### 2.2 `POST /streams` and stream routes

- Routes: `local_api.rs:1036-1042`; `create_action` `local_api/streams.rs:49`;
  `stream_path`/`route` `:67-133`; `create` body `:160-250`; `finish` `:281`.
- Engine source: `local_api.rs:334-340`:
  `without_streams → Err("engine-unavailable")`, else `options.stream_engine`
  or `stream::shared_engine`. `shared_engine` (`src/transcription/stream.rs:183-191`)
  needs `TranscriptionEngine::shared()` **and** `engine.held_selection()`.
- `SharedEngine` (`stream.rs:194-265`) implements `Engine` (`:107-120`):
  `streams()` delegates to the local engine; `begin()` opens a yielding local
  stream; `transcribe()` waits out dictation and calls `engine.foreground(...)`
  with `held(model, &selection)` (never loads/switches a model).
- `Streams::create`/worker (`stream.rs:589+`, windowing at `:700-930`):
  `holds_model`, `begin`, `transcribe`, live windows, partials. Provider mode
  with a parked engine would return `model-not-loaded` or attempt a load.
- Recommendation: in provider mode, make `stream_engine` return
  `Err("engine-unavailable")` (or `provider-not-streamable`) and set
  `capabilities.streams=false` in `capabilities()` (`local_api.rs:170-194`)
  and `serves_streams` (`:117-120`, `:354`). That is a one-line conditional in
  `start_with_meeting_events` around `:334-340` plus docs/tests. A later
  `CloudEngine` impl can drop in without touching the routes.

### 2.3 `/models` and model preparation

- `/models` and `/models/{id}/prepare` (`local_api.rs:1093-1118`) are local
  catalog/preparation endpoints; `model_prepare::stream_model_prepare`
  (`local_api/model_prepare.rs:46-70`) calls
  `TranscriptionServiceHandle::prepare` (`service.rs:175`), which loads the
  local model. These remain local-only; `hex transcribe` must avoid calling
  `prepare` in provider mode.

### 2.4 Embedded service and settings publication

- `run_service` (`local_api.rs:454-525`): embedded (`hex service --embedded`)
  calls `AppSettings::apply_for_embedded_service()` (`:474`) then
  `LocalApi::start_embedded` (`:262-272`); harness paths also use
  `LocalApiOptions { without_streams: true, .. }` (`:505-514`).
- `AppSettings::apply_for_embedded_service_at` (`app_settings/persistence.rs:207-232`)
  only publishes Labs, Chinese output, dictation defaults, vocabulary, and
  transcription device. **It does not call `apply_runtime_values`.** Any
  provider runtime snapshot must also be applied here, or `hex transcribe` with
  no running Hex (embedded service) will not see the provider config.
- Running Hex gets provider runtime through `apply_runtime_values` on launch and
  every save (`app_settings.rs:874-1005`, `apply_runtime` `:862`).

---

## 3. `hex transcribe` and embedded server

- Entry: `src/control/cli/transcribe.rs:36 run` → `:49 transcribe`.
- `transcribe` reads `AppSettings::read()` (`:50-56`), calls `prepare_job`, finds
  an endpoint via `embedded::endpoint()` (`:63`), and runs pieces.
- `prepare_job` (`:79-90`):
  - opens/validates the file with `Pieces`;
  - `model = model.unwrap_or_else(|| settings.transcription.model.as_str())`
    (`:86`);
  - `control::model_selection(settings, &model, language)` (`src/control.rs:1065`,
    `model_request` `:1082`) validates against the **local** catalog, Labs
    gating, custom-model status, and remembered languages.
- `run_pieces` (`:154-240`): builds `/transcriptions?model=<selection.model>&language=<...>`
  (`:165-170`); reads the file in `Pieces` chunks (≤30 s, `pieces.rs`),
  converts each to WAV via `pieces::wav_bytes`, POSTs it (`:184`), and on
  `409 model-not-ready` (non-custom) asks `prepare::consent` then
  `/models/{id}/prepare` and retries the same piece (`:189-201`).
  Error mapping: `refusal` (`:262-318`), `not_ready` (`:320-327`).
- `embedded::endpoint` (`src/control/cli/embedded.rs:34-42`): discovers the
  running Hex (`local_api::discover`), or with none running starts
  `hex service --embedded` through `desktop::background_process::command`
  (`:54`) and reads its one-line JSON endpoint (`:62-83`).
- What `--model` does today: it overrides only the **local catalog model** used
  for the request; the default is `settings.transcription.model`; it does not
  select a provider. `--language` overrides the language.
- Provider-mode changes needed:
  - `prepare_job`: if provider active, resolve the model from the provider
    (`--model` = provider model override if valid for that provider, else the
    configured model) and skip `model_selection`/local validation.
  - `run_pieces`: send provider-compatible query; no `/models/{id}/prepare`
    retry on provider errors; add new error codes to `refusal`.
  - `transcribe`: ensure provider runtime is applied in the CLI process too if
    `cloud::active()` is read globally (or pass provider info explicitly).
    Note the embedded child calls `apply_for_embedded_service`, which must
    apply provider config (section 2.4).
- `hex model install`/`use` while no Hex runs also uses `embedded::endpoint` on
  macOS (`src/control/cli.rs:583-625`); these stay local-model commands.

---

## 4. `TranscriptionService` and its consumers

`src/transcription/service.rs`:

- `TranscriptionService::start` (`:133-153`) spawns one worker (`run` `:336-376`)
  over a capacity-1 sync channel; `TranscriptionServiceHandle` (`:46`) exposes
  `admit_audio` (one clip at a time), `prepare` (`:175-189`), `transcribe`
  (`:191-205`), and `TranscriptionJob::wait_timeout`/`cancel` (`:227-247`).
- Commands: `Prepare` (`:117-121`), `Transcribe` (`:124-131`).
- `prepare` (`:380-398`): if the shared engine holds the selection, prewarms the
  shared model (`with_shared_model`, `:437-494`), else `prepare_own` loads a
  private `WarmTranscriber`.
- `transcribe` (`:496-534`):
  - `heard_nothing` speech-detector short-circuit (`:513-521`, fn `:541`);
  - clips ≤ `SHARED_MAX_SAMPLES` (30 s) try the shared dictation engine via
    `with_shared_model`; long clips only check if it is held then load own
    (`:522-552`);
  - `load` (`:424-432`) and `run_clip` (`:583-602`) are local-model paths;
    timings are only native (`check_timings`, `:606-612`).
- `TranscriptionServiceError` (`:93-104`): `QueueFull`, `Unavailable`,
  `Cancelled`, `Model(String)`, `Inference(String)`, `Timestamps`.
- **Provider integration recommended in the service worker**:
  - In `prepare`: if provider active, validate config/no-op instead of loading
    local (`prepare` `:380`).
  - In `transcribe`: after cancellation check and before `heard_nothing`,
    branch `if provider active { return service_transcribe_cloud(...) }`.
    Convert `AudioClip.samples` (already 16 kHz mono f32) to provider request;
    map provider errors to `TranscriptionServiceError::Inference/Model` for a
    minimal diff, or add a `Provider(String)` variant for better codes.
  - Cancellation: `canceled` is an `AtomicBool`; check before and after the
    HTTP call. `ureq` has no mid-flight cancellation without custom connector;
    the job deadline (`wait_timeout`) and cancel flag do not abort a blocked
    call. Set conservative global timeouts in `net::agent` config; document
    this limitation. `TranscriptionJob::drop` sets cancel, not kill.
  - Long clips: `hex transcribe`/`file_transcript` already split into pieces;
    dictation/meeting clips are bounded. Service `transcribe` may receive long
    clips directly (API/SDK); enforce provider size limit or split using
    `transcription::pieces`.
- Consumers:
  - `/transcriptions`: `local_api/transcriptions.rs:79`.
  - `/models/{id}/prepare`: `local_api/model_prepare.rs:64`.
  - History retranscribe: `src/history/recordings.rs:188-217`. `retranscribe`
    opens `TranscriptionService`, decodes WAV, calls `handle.transcribe(...)`
    and waits up to `RETRANSCRIBE_DEADLINE` (10 min). Error mapping `describe`
    (`:219-229`). UI: `src/rune_ui/history.rs:572-590 installed_models` (only
    local installed models), `choose_model`/`transcribe_pending`/`transcribe_again`
    (`:600-675`), spawns `recordings::retranscribe` at `:668`.
  - Drag-and-drop file transcribe: `src/transcription/file_transcript.rs:148
    transcribe_audio_file`; **explicit local check** at `:159-166`
    (`validate` + `is_installed`); then `TranscriptionService` (`:176`) and
    `transcribe_pieces`/`transcribe_piece` (`:228-303`). UI takes selection from
    `ui.settings.transcription` at `src/rune_ui/drop_transcribe.rs:338` and
    calls at `:653-670`. Provider mode needs the early local check bypassed and
    `FileTranscriptError` mapping for provider errors.
  - Meetings do **not** use `TranscriptionService`; they use `ChunkModel`.

---

## 5. Meetings pipeline

- Chunk transcription:
  - `ChunkModel` (`src/meeting/transcript.rs:629-646`) owns `selection`,
    optional own `Transcriber`, `unavailable`, optional `language`.
  - Construction: rolling `src/meeting/transcript/rolling.rs:347`
    (`run_rolling` `:336`), final pass `src/meeting/transcript/finalize.rs:93`
    and `:115-116` (`transcribe_timed` `:76`), transcribe-again `:115-117`.
  - `transcribe` (`transcript.rs:666-675`): VAD `speech_bounds` (`:130`) skips
    silence, then `transcribe_audible` (`:677-737`).
  - `transcribe_audible`: first tries `TranscriptionEngine::shared()` via
    `background(...)` (`:687-704`, `transcribe_shared` `:739-781`); if not
    available/preempted, loads its own local `Transcriber` via `load_model`
    (`:838-853`) and calls `transcribe_segments`/`transcribe_segments_in`
    (`:720-735`).
  - `transcribe_blocking_chunk` (`:783-808`) waits out dictation and retries.
  - Final track loop: `transcribe_tracks_with` (`finalize.rs:134+`); rolling
    worker (`rolling.rs:...`), `Chunked::Preempted` etc.
- Provider integration: branch at the top of `transcribe_audible` (or
  `transcribe_shared` before engine lookup) when provider active:
  - encode `samples` (16 kHz mono) with `cloud::audio::wav_16k_mono`;
  - language = `self.language` or `self.selection.language` (Auto handling);
  - return `Chunked::Done(SpokenTranscript { transcript: Transcript { text,
    segments: ... }, speech_bounds })`; for untimed providers, a single
    segment covering the chunk or rely on `speech_bounds` clamping used by
    `transcribe_speech`/consumers. Check `Transcript`/`TranscriptSegment`
    shape in `src/transcription/transcript.rs`; meeting Markdown/speakers may
    expect segments/word timings (`meeting/entry.rs`). Simplest v1: one
    segment with the whole chunk text, no word timings (or provider native
    timings when available). `Chunked::Unavailable(err)` on config/auth failure
    (fatal) and `Err` for a retryable per-chunk failure.
  - `ChunkModel::transcribe` still runs local Silero VAD (`speech_bounds`). That
    is a small local model (speech detector) and not the dictation model; it
    works without a dictation model. If its download is missing,
    `speech_bounds` falls back; verify in `speech_detector.rs`.
  - No engine is required; a provider-only meeting never loads a dictation
    model.
- Local-installed gates that would block provider meetings:
  - `src/meeting.rs:490-497` (`transcribe_meeting` path; validates and requires
    `is_installed`);
  - `src/meeting/import.rs:49-53` and `:181 finish_transcription`;
  - `src/meeting/retranscribe.rs:225-235` (`start`: validate + `is_installed`,
    plus `choices_for(selection.model)` language validation);
  - `src/meeting/recovery.rs:199-213` (`available`/`model_installed` for pending
    finals), `:258-261` (`recover`: validate + `is_installed`);
  - `src/control/meetings/import.rs:36-47` (`selected_model_installed` gate for
    `hex meetings import`);
  - `src/meeting/finish.rs:84-89` takes a selection from the caller and calls
    `transcribe`; `meeting/finish.rs:93` and final pass `meeting.rs` paths also
    pass `transcription_selection()` (e.g. `meeting.rs:1280`).
  - Replace these local checks with a shared ready helper
    (`transcription_ready(selection)`), and where the selection/language is
    only valid for local models, derive provider language/model instead.
    `meeting/retranscribe.rs` `choices_for` and the UI's again menu
    (`src/rune_ui/meetings/again.rs`) may not list provider models; in v1
    either keep Transcribe again local-only when no local model is installed or
    add the active provider to the menu and route provider selections.
- Meeting summary/notes/OpenCode are separate and unaffected.

---

## 6. Settings: persistence, CLI keys, host reload

### 6.1 Data and runtime

- `AppSettings` struct: `src/app_settings.rs:304-425`; relevant fields:
  `transcription: TranscriptionSelection` (`:383`), `transcription_device`
  (`:394`), `transcription_recents` (`:395`), `labs` (`:424`),
  `meetings` (`:414`).
- `Default for AppSettings`: `app_settings.rs:522-590`.
- Model selection helpers: `transcription_for_model` (`:638-651`),
  `remember_transcription` (`:653-663`), `save_transcription` (`:670-676`).
- Load/save: `AppSettings::load` (`:704`), `read` (`:849`), `apply_runtime`
  (`:862`), `apply_runtime_values` (`:874-1005`); local selection published to
  a `RwLock` at `:988-990` and `set_transcription_selection`/`transcription_selection`
  at `:1313-1326`.
- Persistence: `src/app_settings/persistence.rs`:
  - `load_checked_from` (`:164-178`), `read_from` (`:183`),
    `apply_for_embedded_service` (`:191-203`), `_at` (`:207-232`),
    `update`/`update_at` (`:340-368`), `refreshed` (`:397-420`),
    `write_locked` (`:439+`), `merge` (`:528-555`), `as_saved` (`:493+`).
  - `update` does a read/merge/write transaction; `merge` recurses into JSON
    objects, so map entries (e.g. per-provider models) merge correctly and
    removals must be represented by an explicit `null`/absence in the candidate
    object (a candidate map missing a key removes it when base has it and
    candidate is not equal — verify with a test).
  - `write_locked` uses `durable::write` (not private); hence keys should not
    be stored in `AppSettings` (matches `cloud/secrets.rs`).
- Startup reads `AppSettings::load_for_launch()` (Linux `app.rs:479`, it calls
  `apply_runtime` in `persistence.rs:151`), `AppSettings::load()` on Windows
  (`windows/rune.rs` startup; `app_settings.rs:704`), macOS `load_for_launch`
  (`macos_rune.rs:337`).

### 6.2 CLI key parity (`hex settings`)

- Registry: `src/control/settings.rs:69-71 keys()` = `KEYS` + `CAPTURE_KEYS` +
  `SCREENSHOT_KEYS`; keys in `src/control/settings/registry.rs` (`Kind` `:17-35`,
  `Key` `:51-67`; JSON examples at `:109`, `:225`, `:1206`).
- `apply` (`control/settings.rs:272+`): finds key, `parse` (`:611-710`),
  serializes settings to JSON and sets `pointer(key)` (`:260-267`), then
  deserializes into `AppSettings`, so unknown fields fail.
  `Kind::Json` parses arbitrary JSON (`:705`), with special cases for
  `labs.auto_languages`/`meeting_radar_terms` (`:689-704`).
- **Parity test** `every_persisted_setting_has_a_cli_key`
  (`control/settings.rs:1088-1141`): walks every leaf of the serialized
  `AppSettings` (with `vocabulary` and explicit `meetings.retention` etc. filled
  in) and requires each path to be equal to or under a `KEYS` key, `INTERNAL`,
  or `OWN_COMMAND`; it also requires `json.pointer(pointer(key.key))` to exist
  and keys to be unique.
  - Adding `providers: { active, models, base_urls? }` to `AppSettings` means
    every leaf (e.g. `providers.active`, `providers.models.openai`) must be
    covered by a key (e.g. `providers` Json, or `providers.active` Boolean/Choice
    + `providers.models` Json; a key `providers` covers all `providers.*`).
  - `get/list` serialize the whole settings object and print values
    (`list` `:138`, `get` `:148`), which is another reason API keys live in
    `providers.json`, not `AppSettings`. If `providers` models/base URLs are
    non-secret, they can be a `providers` JSON key; if finer keys are wanted,
    add them explicitly.
  - Optional value formatting: `value_of`/`convert` around `:470-560`; `Kind::Json`
    returns parsed JSON.
- `hex settings set/apply` flow: `src/control/host.rs:392 set_setting` /
  `:404 apply_settings` → `commit` (`:416-435`) → `Host::save`
  (`trait Host` `:35-72`) → host-specific save; effects applied after.
- `apply_all` (`control/settings.rs:475+`) and `model_request`
  (`control.rs:1082`) handle `transcription.model`/`transcription.language`
  together for Home Manager/`hex settings apply`; provider keys in a bulk apply
  may need an exemption or separate handling. Check `apply_all` around
  `control/settings.rs:475-590` before adding `providers.active`.
- Policy: `src/policy.rs:153-165 setting_lock` only names a few keys; provider
  mode has no enterprise lock today. Consider adding one or documenting that
  provider settings are not policy-locked (and `compat.rs::NEEDS` if provider
  settings should be OS/capability-gated).

### 6.3 Host reload and UI save

- Shared `Ui::update` (`src/rune_ui.rs:834-838`) clones `drafted()`, applies the
  closure, and `commit` (`:840-869`):
  - live: `backend.save(&self.settings, &candidate)`; error sets `self.error`
    and leaves UI settings alone;
  - fixture: increments `saved` and adopts candidate.
  - drafts from text fields are committed by `save_drafts` (`:914-929`,
    `DRAFT_DELAY`) or `flush_drafts`; `drafted_inner` (`:880-899`) projects
    modes/vocabulary/labs/radar terms. Any new text field (API key, model/base
    URL, custom provider) needs a projection there or an explicit save button.
- Host backends:
  - Linux `Backend::save` (`src/rune_ui/linux_host.rs:94-101`) →
    `HostHandle::save_settings` (`linux/app.rs:314-324`) → `base.update` +
    `adopt_settings`; listener updates in place; external edits adopted by
    `reload_changed_settings` every 2 s (`:930-934`).
  - Windows `Backend::save` (`src/rune_ui/windows_host.rs:91-102`) →
    `base.update` then `Request::ReloadSettings`; runtime `handle` (`windows/app.rs:372`)
    → `reload_settings` (`:381`) → `apply_settings` (`:754`). External settings
    are polled every 2 s (`:957-962`).
  - macOS `Backend::save` (`src/rune_ui/macos_host.rs:122-134`) →
    `base.update` then `Request::ReloadSettings`; runtime `macos_rune/request.rs:11`
    + `runtime.rs:305` → `reload_settings` (`:332`). Listener follows
    `settings.json` itself.
- `Request` enums are per-OS, shared by Rune host modules:
  - Linux `HostRequest` (`linux/app.rs:202-215`), handled at `:276-307`.
  - Windows `Request` (`windows/rune.rs:62-92`), handled at `windows/app.rs:338-378`.
  - macOS `Request` (`macos_rune/request.rs:11-52`), handled at
    `macos_rune/runtime.rs:268-312`.
  - Rune `Request::ChooseModel` call sites include `src/rune_ui/picker.rs:454,472,487`,
    `found.rs:143`, `found_choice.rs:178`, `model_import.rs:263`,
    `onboarding.rs:184`, `general.rs:212`, plus tray/menu calls
    (`linux/tray.rs:335`, `windows/rune.rs:991`, `macos_rune/control.rs:279`).

### 6.4 Model selection change flow

- UI `picker::choose` (`src/rune_ui/picker.rs:434-460`) compares with current
  saved selection and ready state, then `Request::ChooseModel { model, language }`.
  `choose_language` (`:463-489`) either keeps the current model and changes
  language or opens the picker for a good model.
- Linux: `HostHandle::request` `ChooseModel` (`linux/app.rs:290-292`) →
  `choose_transcription` (`:1250-1258`) → `manual_choice()` +
  `prepare_transcription(selection, false, false)` (download allowed, not
  automatic). `refresh` commits the selection once loaded and updates the
  listener; the running listener swaps (`linux/dictation.rs:587-596`) or the
  host starts one.
- Windows: `handle` `ChooseModel` (`windows/app.rs:349`) → `choose_model`
  (`:455-462`) → `start_preparation(selection,false)`; `refresh` commits and
  applies; listener receives update or starts.
- macOS: `runtime.rs:270-274` → `manual_choice` + `start_preparation`.
- `hex model use`/`install`: `control/host.rs:439-530` (`use_model`,
  `wait_for_model`), `control.rs:1065-1151`; `hex model use` calls
  `host.choose_model` and waits for the local selection. Provider mode should
  either reject these with a clear message or set `providers.active = local`
  as part of the switch; otherwise `hex model use` appears to succeed while
  dictation still uses the cloud.

---

## 7. Rune UI

### 7.1 General speech model row

- `src/rune_ui/general.rs:54 basics_rows` builds General's rows; the local
  `model` name is computed at `:56`; `language_row` at `:149`; the Speech model
  row is constructed at `:153-235`:
  - `value_button(p, "transcription-control", tr("Speech model"),
    model.name, chevron, super::picker::open)` (`:153-160`);
  - `checking`/`missing_model` logic (`:161-222`) shows "Verifying/Loading",
    "No speech model installed…" with Download / Use a model file buttons, or
    `s::transcription_status(ui, p)` (`settings.rs:954`);
  - `icon_described_row(p, "transcription", &WAVE, tr("Speech model"), description, control)`
    (`:225-234`).
- `missing_model` (`:242-262`) calls `picker`/`onboarding::progress` and local
  `installed`/`ready`; in provider mode this must short-circuit (provider ready
  means no missing-model warning).
- Labs › New settings window grouping: `src/rune_ui/general/page_v2.rs:24-83`
  `GROUPS` places rows by longest key prefix; `transcription` group at `:49-66`
  currently has `transcription-language`, `chinese`, `auto-languages`,
  `my-languages`, `your-languages`, `transcription`, `speech-engine`,
  `input-source`. A new row key such as `transcription-provider` /
  `provider-api-key` must be added to that list in the desired order; `place`
  otherwise falls to "More" (`:105-116`). `search_copy` (`:201+`) maps v2 names
  to search entries; `search_group` (`:190+`).
- Labs › New settings window tests:
  `src/rune_ui/settings_rows_tests.rs:89 headings_sit_on_their_groups_edge_in_the_figma_type`,
  `:164 rows_keep_the_figma_rhythm...`, `:202 search_finds_general_rows_by_the_labs_names_and_groups`,
  `:254 the_agent_setup_sits_high...`, and `page_v2.rs:451-480` group/icon
  unit tests. A new row can shift group heights/positions and break the
  hard-coded group list (`GROUPS` at `settings_rows_tests.rs:12-21`) or
  `search_finds_general_rows...`; update those tests if row count/order
  changes.

### 7.2 Speech model picker modal

- `src/rune_ui/picker.rs`: `open` (`:151-164`), `choose` (`:434-460`),
  `choose_language` (`:463-489`), `close`/`on_close` (`:404-418`), `cancel`
  (`:420-424`); compare/list submodules `compare.rs`, `facts.rs`, `list.rs`.
- `Modal` enum: `src/rune_ui/overlays.rs:5-18` (`Picker`, `Explainer`,
  `SoundSets`, `Vocabulary`, `Calls`, `HistoryStats`, `AgentSetup`,
  `RoutingRules`); modal wiring: `ui.open_modal`/`close_modal` in
  `src/rune_ui.rs:1140-1167`, rendering `Some(Modal::Picker)` at `:1624`.
- Existing modal shell: `controls::modal_sheet`/`modal_panel` and `modal_scroll_body`
  (`docs/design-system.md:250`); text/widget patterns are in `controls.rs`.
- Recommendation: add a separate `Modal::Provider` (or `ProviderModel`) and a
  `src/rune_ui/providers.rs` module for:
  - provider select row (Local + providers),
  - provider model row / picker,
  - API key text row (only for a cloud provider) and save/clear,
  - optional "Test provider" button (`hex provider test` if the team adds it).
  Reusing `Modal::Picker` is possible but `picker.rs`/`compare.rs`/`list.rs` are
  built around local model catalog/installed/deletion/import state; overloading
  it risks breaking picker tests and readability. A second modal only needs
  wiring in `overlays.rs`, `rune_ui.rs` modal open/close/render, and new tests.
  Keep `transcription-control` as the current local speech model button; in
  provider mode either hide the local Speech model row or show the provider
  model row with the same row key? Hiding/replacing changes row keys and
  search; a separate row with its own key + catalog entry is cleaner.

### 7.3 Text inputs and save

- `rune_kit::TextInput` usage pattern: `src/rune_ui/labs/stop_phrase.rs:16-32`
  (`TextInput::new(&ui.lab_store.stop_phrase).placeholder(...).width(...).invalid(...).on_edit(|ui| &mut ui.lab_store.stop_phrase).build(p.k).key(...)`),
  inside a `col`/`row` with a label; state is a `TextEdit` in a pane struct
  (e.g. `src/rune_ui/labs.rs:134-156`, `src/rune_ui/modes.rs:83-135`,
  `src/rune_ui/meetings.rs:286-293`).
- Draft/save integration: `Ui::drafted_inner` (`rune_ui.rs:880-899`) and
  `drafts`/`drafts_inner`/`save_drafts` (`:901-929`), plus pane-specific
  `project` methods (e.g. `labs::Store::project_phrase`,
  `src/rune_ui/labs.rs:202`). For an API-key field:
  - add `TextEdit` state (new `Ui.providers` or in new module state),
  - project it into `AppSettings.providers` only when non-empty/valid, or better,
    save the key through `cloud::secrets::set_key` when the user presses
    Enter/Save (avoids writing keys through `settings.json` and avoids
    `hex settings` exposure);
  - if keys are entered in UI via `secrets::set_key`, no `AppSettings` change
    is required for the key; the UI can indicate "stored" from
    `secrets::saved_key`/`has_key`, and clearing calls `secrets::remove_key`.
    This is the privacy-clean path.
- Privacy: `secrets.rs` deliberately keeps keys out of `settings.json` and
  `hex settings`. Note that `TextInput`/accessibility tree exposes the field
  value; check `rune_kit::TextInput` for a password/masking mode before
  rendering a real key. If none exists, show a masked placeholder/status
  ("Key saved") and use a modal/command for entry, or add masking upstream in
  Rune (which AGENTS.md says should be reported upstream rather than worked
  around).

### 7.4 i18n

- `src/desktop/i18n.rs`: `tr`/`tr_fill`/`tr_named`/`tr_both`; tables in
  `strings.rs` (6 columns: pl/zh/ja/de/es/uk), `french.rs`, `portuguese.rs`,
  `russian.rs`, `hungarian.rs`, `turkish.rs`, and `traditional_chinese.rs`
  derived from simplified.
- Tests:
  - `every_translated_string_has_every_language` (`i18n.rs:961-971`) scans
    `SOURCES` (`:715+`) with `translated_literals` (`:900-931`) for `tr(`,
    `tr_fill(`, `tr_named(`, `tr_both(` string literals at call sites and
    requires every language table entry. **A new UI module must be added to
    `SOURCES`**; every new `tr("…")` literal must be translated in all tables
    (or reuse existing strings).
  - `every_interface_string_has_every_language_table` (`:934-958`) checks
    extra-language tables are neither missing nor stale.
  - Tests for strings not at `tr` call sites: e.g.
    `every_lab_card_string_has_every_language`, `every_listener_status_has_every_language`
    (`:1040-1056`). If provider display names/statuses are emitted through
    `tr` at call sites they are covered; if generated from constants, add a
    similar test.
- Keep new strings minimal and reuse existing keys ("Speech model", "Download",
  "Language", "Remove", etc.) where possible to limit translation work.

### 7.5 Accessibility and search catalog

- `src/rune_ui/accessibility_tests.rs`:
  - `every_control_in_every_scene_has_a_name` (`:124-146`) scans **every**
    scene in `SCENES` and fails any control (role in `CONTROLS` or with
    click/focus actions) without an AccessKit name. Every new row/button/field
    must have an accessible name (via label/key); text inputs with only a
    placeholder may fail — `stop_phrase` names its row with `text(tr("Phrase"))`
    but verify the TextInput's own accessible name.
  - `settings_switches_say_whether_they_are_on` (`:265`), 
    `choices_name_what_they_choose_and_read_their_value` (`:283`, asserts
    `transcription-control` name "Speech model" and value "Parakeet Unified
    English" on `portal`), `the_model_picker_is_a_named_modal_dialog`
    (`:349-370`, clicks `transcription-control`, expects `Modal::Picker` and
    dialog key `transcription-picker`). Adding a new provider modal/row should
    not break these unless the local Speech model row/picker changes; if
    provider rows appear only when active != local (default local), these
    default-scene tests stay valid.
- Settings search registry: `src/rune_ui/find_popover/catalog.rs:1-5` says
  `scripts/check find_popover` fails when a drawn settings row lacks an entry
  or its title/section drifts; `entries` (`:63-137`), `general` entries
  (`:250-300`: `transcription-language` at `:267`, `transcription` at `:281`).
  `every_settings_row_can_be_found_by_its_title_and_section`
  (`find_popover/tests.rs:73-139`) renders **every scene**, every pane, every
  row with `test_id == controls::SETTING_ROW`, and requires a matching catalog
  entry whose title equals the row's label (with modifier replacement) and
  whose `section` equals the row's visible heading. Any new General row must:
  - get `c.add(g, "<key>", None/section, tr_both("<title>"))` in `catalog.rs`
    (or `search_copy` mapping in `page_v2.rs`),
  - match the heading (`Transcription` under rows-v2; `None`/classic under
    classic, matching how `transcription` is indexed),
  - have all translated titles in i18n tables.
  Row keys starting with `transcription` may be grouped; confirm with the test.

### 7.6 Goldens and scenes

- `src/rune_ui/tests.rs:4456-4685` golden harness; `check_golden`/`check_render`
  (`:4526-4560`), `Goldens` collector (`:4654-4675`), `goldens()` list
  (`:4686-4727`), `platform_goldens()` (`tests/panes.rs:2688-2725`).
- Goldens live in `tests/golden/rune-*.png` (most) and
  `tests/golden/linux/` for a few capture capsule images; compare tolerance is
  small; Linux-only; `HEX_UPDATE_GOLDENS=1 scripts/check rune_ui` rewrites them
  (`docs/design-system.md:356-381`).
- Scenes likely affected by adding General rows:
  - `portal` (General, default Linux fixture) → `rune-portal-dark.png`,
    `rune-portal-light.png`; `portal-toggle-cancel`?
  - `mac-settings` (classic General) → `rune-mac-settings-dark/light.png`;
  - `windows-settings` → `rune-windows-settings-light.png`;
  - `mac-settings-rows` / `-reset` / variants: note `mac-settings-rows` itself
    has no whole-window golden in the list above (only `mac-settings-rows-reset-*`
    and `rune-mac-settings-*` variants; `settings_rows_tests` checks geometry,
    not pixels). `mac-settings-rows-reset` uses `settings_window` fixture and
    will change if the transcription group grows.
  - `mac-settings-search`/sidebar search goldens if catalog results change;
    adding a row changes search results only if query matches; `find_popover`
    tests likely still pass if catalog is updated.
  - `tests/golden/rune-mac-settings-rows-...` check `ls tests/golden` for exact
    files; any scene rendering General/picker in dark/light may need updates.
  - Picker modal scenes (`picker`, `picker-downloading`, `picker-custom-models`,
    `picker-found`, `picker-japanese`...) if the picker is extended.
- New scenes for provider UI are recommended (e.g. `mac-settings-provider`,
  `provider-picker`, `provider-key`) for `--snap` and goldens; `--list-scenes`
  is driven by `SCENES` in `src/rune_ui/scenes.rs:15+`.
- Design rules: `docs/design-system.md` — use `rune-kit` components/Hex
  `controls`/`lists`, tokens only, sentence case, "Hex" in copy, AccessKit
  names, at most one accent Primary per screen, `platform::Capabilities` for
  OS-specific rows with reasons in `platform::DIFFERENCES`. Provider mode
  should be cross-OS (no capability gate) unless deliberately restricted.

---

## 8. Build/test environment and code shape

- Dependencies already present (`Cargo.toml`): `ureq 3.4.2` with `native-tls`
  (`:120-122`), `native-tls 0.2.18` (`:195-197`), `hound 3.5.1` (`:89`), `serde`
  (`:103`), `serde_json` (`:104`), `url` (`:110`), `sha2` (`:101`), `tracing`,
  `zeroize`, `symphonia`, etc. No new crate is needed for cloud HTTP/WAV/base64
  if `cloud/audio.rs` is used. `src/cloud/secrets.rs` uses
  `durable::write_private`, `app_paths::support_dir`, `app_paths::create_private_dir`
  (all exist: `durable.rs:84`, `app_paths.rs:31,117`).
- Outbound HTTPS must go through `src/net` (`AGENTS.md`): `net::agent(url, |config| ...)`
  (`src/net.rs:39-44`) gives platform TLS/proxy handling; `net::loopback_agent`
  (`:59-65`) restricts to loopback for tests; `net::reason`/`net::unreachable`
  produce user-facing errors (`:115-160`). Do not use raw `ureq::post` directly
  or shell out to curl.
- Request pattern to copy: `src/capture_host/routing/opencode.rs:86-126`
  (`https_post`: `net::agent(url, |config| config.timeout_global(...).http_status_as_error(false))`,
  headers, `send(body)`, status, bounded body read). For multipart OpenAI-style
  uploads, ureq 3 can send raw `multipart/form-data` bytes manually (build the
  boundary body yourself) or `ureq::send_json` for base64/JSON providers; avoid
  adding a multipart crate.
- Loopback HTTP test patterns:
  - `src/personal_commands/tests/host_apis.rs:13-60` (`TcpListener::bind("127.0.0.1:0")`,
    a server thread reading the request and writing a raw HTTP response with
    `Content-Length`, `Connection: close`);
  - `src/net/proxy_sign_in_tests.rs:25` (listener + HTTP);
  - `src/local_api.rs` and `src/local_api/streams.rs` tests bind real local API
    ports and send raw HTTP;
  - `src/desktop/opencode_service.rs` uses a `fixture("http://127.0.0.1:1/")`
    style and local servers; check its test helpers for request recording.
  For provider tests, expose a `base_url` (or `#[cfg(test)]` endpoint override)
  on the provider config so adapters are tested against a loopback server with
  recorded requests, status codes, timeouts, malformed JSON, auth errors; plus
  pure unit tests for request building/response parsing/WAV/base64.
- `scripts/check` (`scripts/check`):
  - stages: `cargo fmt --all --check` (exit 10), `python3 scripts/code-shape.py --check`
    (13), Nix pin checks (14), `cargo clippy --locked ... --all-targets --features onnx-benchmark -- -D warnings`
    (11) when no filter, then tests via `cargo nextest run --locked ... "$@"`
    (12; falls back to `cargo test`). Pass filters: `scripts/check meeting::query`;
    multiple filters allowed (`scripts/check labs control::settings ...`).
  - `HEX_NO_AUDIO=1` is exported; tests must not play audio/wake displays.
  - Headless renders: `cargo run -- app -- --snap /tmp/hex.png --scene <name>`,
    `--list-scenes`, `--theme light/dark`, `scripts/snap-set.sh`. On GPU-less
    Linux set `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`.
  - `HEX_UPDATE_LABS_JSON=1 scripts/check labs::web` only for Labs changes.
- Code size (`scripts/code-shape.py`): source files warn >800 non-test lines,
  fail >1500 non-test lines; test files warn >1000. Inline `#[cfg(test)]`
  excluded. Ceilings in `scripts/file-size-exceptions.txt` only ratchet down.
  Files relevant here are already large (engine.rs, local_api.rs, app.rs,
  general.rs, settings.rs, etc.), so new provider logic must live in new small
  modules (`src/cloud/*`, `src/rune_ui/providers.rs`, `app_settings/providers.rs`)
  and existing files should gain only thin call-site branches. Check
  `python3 scripts/code-shape.py --check` after edits.
- `AGENTS.md`: `dev` branch, PR-only; clippy `-D warnings`; new features land via
  Labs off by default **if unproven/user-requested** (consider whether provider
  mode should be a Labs feature — see risks). Any UI change needs goldens in
  the same PR.

---

## 9. Recommended minimal-diff architecture (detail)

### 9.1 Settings and secrets

- Add `pub providers: crate::cloud::catalog::ProviderSettings` to `AppSettings`
  (`src/app_settings.rs:304-425`), defaulting to local
  (`ProviderSettings::default()`, `catalog.rs:297-310`):
  `active: Option<ProviderId>` (`None` = local),
  `models: BTreeMap<ProviderId, String>`,
  `custom_base_url: Option<String>`, `custom_model: Option<String>`.
  Keys are **not** in this struct; they are in `cloud::secrets` (`providers.json`,
  owner-only, env fallback). `catalog.rs`'s own doc already names
  `hex settings set providers.models '{"openai":"…"}'`, so the intended CLI
  surface is per-field keys under `providers.*`.
- Serialization must be stable/backward-compatible: absent `providers` or
  `providers.active` = local; unknown provider ids in `models` are ignored at
  runtime (not fatal); old builds keep unknown fields via `keep_unknown`
  (`persistence.rs:507+`). Note `ProviderSettings` currently serializes
  `active: None` and the custom options as `null`; keep that (or handle it in
  the parity test) because `every_persisted_setting_has_a_cli_key` requires
  `json.pointer(pointer(key))` to exist for every key — a skipped field would
  make `providers.active` or `providers.custom_model` fail that check.
- `apply_runtime_values` (`app_settings.rs:874`): call
  `crate::cloud::apply(&self.providers)` (writes a `RwLock`/`OnceLock` snapshot
  read by hosts/services/meetings). Also call it in
  `apply_for_embedded_service_at` (`persistence.rs:207-232`) and anywhere that
  publishes settings for a process without a normal launch (embedded service).
- CLI keys: add `providers.active` (Kind::Choice over `local` + provider ids;
  `Choice` parse lowercases and maps `-` to `_`, so keep ids snake_case),
  `providers.models` (Kind::Json; leaves `providers.models.openai` are covered
  by the prefix check), `providers.custom_base_url` (optional Text; `none`
  clears it) and `providers.custom_model` (optional Text) to `registry.rs`, or
  add a single `providers` Json key as well/instead. Ensure
  `every_persisted_setting_has_a_cli_key` passes and add `set/get/apply`
  tests (including invalid provider id and `none` clearing). A `Choice` for
  `providers.active` needs a `"local"` entry mapping to `None` (the generic
  Choice parser produces a string; `ProviderSettings.active` is
  `Option<ProviderId>`, so either use a custom parse path like
  `labs.auto_languages`, or model `active` as a `Kind::Text` with a custom
  validator; see `control/settings.rs:689-705`).
  Document `hex provider`/`hex settings` flow in `docs/cli.md` and
  `site/public/docs` if user-facing.
- Policy/shape: decide whether provider mode is a Labs feature. `AGENTS.md`
  says unproven/new features land in Labs off by default; however the user
  asked for a hybrid mode as a product feature. If gated, add `Feature` in
  `src/labs/feature.rs`, settings key `labs.providers` (or similar), CLI key,
  `site/src/labs.json`, translations for lab title/summary, and gate the
  provider branches (where work starts) as well as UI. If not gated (explicitly
  accepted product scope), state that in the PR and skip Labs; this is a
  product decision for the lead.

### 9.2 Runtime snapshot and provider trait

- `src/cloud/mod.rs`:
  ```rust
  pub(crate) struct ActiveProvider { id: ProviderId, model: String, base_url: String, api_key: Option<String> }
  pub(crate) fn apply(settings: &ProviderSettings);
  pub(crate) fn active() -> Option<ActiveProvider>; // cheap clone/Arc
  pub(crate) fn ready() -> bool; // ProviderSettings::ready() + secrets::has_key (or Custom)
  pub(crate) fn model_label() -> Option<String>; // catalog::label_for
  pub(crate) fn transcribe_clip(samples: &[f32], language: Option<&str>, terms: &[String])
      -> Result<CloudResult, String>;
  ```
  `active()` should read a `RwLock<Option<Arc<...>>>` set by `apply`; no disk
  access per dictation. `ready()` consults `secrets::has_key`; key lookup reads
  the small `providers.json` (or cache it, with invalidation when UI saves);
  keep it cheap. `ProviderSettings::setup_problem()` (`catalog.rs:349-360`)
  already reports missing model/base URL; `ready()` (`:362-365`) checks that.
- The per-wire adapters **already exist** in `cloud/providers.rs`:
  `providers::transcribe(&ProviderRequest { provider, model, api_key, base_url,
  language, terms, samples }) -> Result<CloudResult, String>`
  (`providers.rs:37-62`), covering OpenAI/OpenAI-compatible/xAI/Gemini/
  Deepgram/AssemblyAI Sync/ElevenLabs/OpenRouter. `cloud/http.rs` already
  implements multipart, timeouts (`REQUEST_TIMEOUT` 120 s, `POLL_TIMEOUT` 180 s),
  bounded bodies, error classification and key redaction. `cloud/result.rs`
  converts `CloudResult` into `Heard` (dictation) or `Transcript`
  (service/API/meetings) and enforces native timings via `has_timings_for`.
  So `cloud/mod.rs` should only:
  - hold the `ProviderSettings` snapshot (`apply`/`active`);
  - resolve `api_key = secrets::key(provider)` (Custom may be keyless,
    `providers.rs:47-52`), `base_url = settings.base_url_for(provider)`,
    `model = settings.model_for(provider)` (`catalog.rs:316-347`);
  - call `providers::transcribe` and map errors to the local
    `TranscriptionServiceError`/CLI codes (consider a small `CloudError` enum
    around the existing `String` errors if callers need auth/rate-limit codes;
    otherwise `providers::transcribe`'s messages are already user-facing);
  - expose `label_for`/`model_label` and `ready()`.
  - Add `mod gemini;`/`mod mod` wiring in `src/main.rs` (`mod cloud;` near
    `mod transcription;`, line ~96) and `src/cloud/mod.rs` declaring
    `audio`, `catalog`, `http`, `providers`, `result`, `secrets`.
- No new dependencies are needed: `net::agent` (ureq 3.4.2), `serde_json`, and
  `hound`/the manual WAV/base64 in `cloud/audio.rs` cover everything.

### 9.3 Dictation interception

1. **Suppress local streaming / pause chunks in provider mode.**
   - `src/linux/dictation_helpers.rs:159 stream_when_due`: return early when
     `cloud::active().is_some()`.
   - `src/windows/dictation.rs:1069,1090`: wrap `capture.begin_stream(&engine)`
     with `if cloud::active().is_none()`.
   - Guard `engine.reload` / `engine.start(next)` swap paths:
     `linux/dictation.rs:588-596`, `windows/dictation.rs:491-500`; in provider
     mode do not swap/load a local engine. If local model preparation completes
     while provider active (e.g., user started a download), ignore/queue for
     later or leave parked; do not call `TranscriptionEngine::start(next)`.
   - Guard `capture_host` words (`capture_host/words.rs:376-425`) in provider
     mode: either skip word-chunk transcription (Annotate text still works via
     other paths?) or keep local-only if a local model is installed. This is
     an independent local feature; v1 should explicitly decide and test.
2. **Pending transcript helper in engine (small additive change).**
   - Add to `src/transcription/engine.rs` near `PendingTranscript`/`Transcribed`:
     ```rust
     impl TranscriptionEngine {
         /// A `PendingTranscript` backed by detached work (cloud provider),
         /// not by the engine worker or a local model.
         pub(crate) fn detached(work: impl FnOnce(&CancelToken) -> Result<Transcribed, String> + Send + 'static) -> PendingTranscript
     }
     ```
     It creates `mpsc::channel`, `CancelToken`, spawns a named thread
     (`hex-cloud-transcription`), runs `work(&cancel)`, sends `Reply::Done`,
     and constructs `PendingTranscript` with `stream_cancel: None`,
     `chunk_cancel: None`, `job` deadline from `Deadlines` (or a cloud timeout
     like 120 s), fresh `stalled`. On `Drop`/timeout, `cancel` is set; the
     thread should check it before sending and skip a late result. Alternatively
     place the free function in `cloud` and expose a small
     `engine::pending_from_work`; keeping it in `engine` keeps `Reply` private.
   - `Transcribed` for cloud: `model: None`, `text`, `language: provider
     language or requested`, `ocr_prompt: None` (or provider prompt if we opt to
     pass OCR text as prompt—not v1), `source: Source::Offline`,
     `finish_ms`.
3. **Linux `queue_clip`** (`linux/dictation/finish.rs:153-190`):
   - Compute `language` from `engine.held_selection()` else
     `transcription_selection()` as today (or provider language override; if
     language is `"auto"` and provider can auto-detect, pass Auto).
   - After `let samples = ...;` and `Recording::keep`, branch:
     ```rust
     let transcript = match crate::cloud::active() {
         Some(provider) if crate::cloud::ready() => crate::cloud::finish_pending(&samples, &language, &job.ocr, provider)?,
         _ => engine.finish_with_ocr(stream, pause_chunks, samples, job.ocr)?,
     };
     ```
     (`finish_pending` calls `cloud::transcribe_clip` inside
     `TranscriptionEngine::detached`.) Drop `stream`/`pause_chunks` when cloud
     branch is taken; in provider mode they should be `None` anyway due to step 1.
   - Provider error handling: `finish_pending` can return `Err` synchronously
     for config issues (before queueing); per-job errors come through
     `PendingTranscript::wait()` and flow through the existing `fail(...)`
     path in `linux/dictation.rs:291-...`.
   - Do the same in `salvage_capture` (already shares `queue_clip`) and in
     `/dictations` `Effect::Finish` (`linux/dictation.rs:767`): call a shared
     helper (e.g. `crate::cloud::finish_pending` or a small
     `dictation_finish(engine, stream, chunks, samples, ocr)` helper) instead
     of duplicating branches.
4. **Windows** mirrors the above in `windows/dictation/finish.rs:143-184`,
   `windows/dictation.rs:645-659` (`/dictations`), and `:1069,1090` /
   `:491-500` guards.
5. **History label**: change `history::dictation_model()` (`history.rs:252`) to
   return `crate::cloud::model_label().or_else(local path)` when provider mode
   is active. This automatically covers `HistoryDraft.model` and
   `dictation/modes/output.rs:455`; ensure history display/export handles the
   new label. Also update `control/host.rs status`/`ModelReport` to report
   provider (see §9.6).
6. **`hex status` / listener state**: host `start` readiness must accept
   provider mode; listener status when provider misconfigured should surface a
   clear error (not "no speech model installed"). `ListenerStatus` has an
   existing set (`src/desktop/host.rs`; `every_listener_status_has_every_language`
   checks its names); reuse `ModelRequired` with a provider-specific message
   for v1, or add a status + translations.

### 9.4 `/transcriptions` and `TranscriptionService`

1. **Service branch (recommended)**:
   - `prepare` (`service.rs:380`): if `cloud::active().is_some()`, check
     provider readiness and return `Ok(())` / `Provider` error without loading
     a local model.
   - `transcribe` (`service.rs:496`): after `check_canceled`, if provider
     active:
     - use `clip.samples` (already normalized 16 kHz mono), call
       `cloud::transcribe_clip` (with timings if supported; otherwise return
       `TranscriptionServiceError::Timestamps` for timed requests that
       provider cannot satisfy, or map provider timings);
     - return `Transcript { text, segments, .. }`;
     - check cancellation before/after; the cloud call should have a bounded
       timeout.
   - This makes `/transcriptions`, `hex transcribe` (running or embedded),
     History retranscribe, and `drop_transcribe` work through one path.
   - Add error variant(s): e.g.
     `TranscriptionServiceError::Provider { code: &'static str, message: String }`
     or map to `Inference`; then update exhaustive matches in
     `local_api/transcriptions.rs:111-136`, `history/recordings.rs:219-229`,
     `file_transcript.rs:306-323`, and any tests. Adding a `Provider` variant
     lets `/transcriptions` return `502`/`401` with codes and `hex transcribe`
     show a useful message; otherwise the CLI only says "Hex couldn't
     transcribe it".
2. **`transcription_action` readiness** (`local_api.rs:1160-1163`):
   - if provider active: replace local `is_ready` with
     `cloud::ready_for(&selection/provider)`; if misconfigured return a code
     (e.g. `409 provider-not-ready` or `503 provider-unavailable`). Update
     `hex transcribe` `refusal` (`transcribe.rs:262`) for new codes.
   - Keep query parsing permissive enough for existing clients; decide model
     query semantics (see §2.1). For `timestamps=segment|word`: provider must
     support it or return `422 unsupported-timestamps` (existing mapping).
3. **`/streams`**: return `engine-unavailable` in provider mode (see §2.2) and
   report `capabilities.streams=false`; update `docs/streams.md` if it says
   otherwise.
4. **History retranscribe UI** (`rune_ui/history.rs:572-675`):
   - When provider active, `installed_models` should include a provider entry
     (or `hex` should label that Transcribe again uses the provider) and
     `retranscribe` should use the provider model/label. If the menu shows both
     local and provider entries, `TranscriptionSelection` needs an explicit
     backend/target so choosing a local model forces local mode; in v1 the
     minimal approach is provider-only menu when provider mode is active
     (local models hidden or disabled) and a local-only menu when local mode is
     active. `recordings::retranscribe` calls the service; if service branches
     on `cloud::active()`, the provider path works automatically, and
     `Again.model` label should be `cloud::model_label()`.
   - `file_transcript::transcribe_audio_file`: bypass `validate`/`is_installed`
     (`file_transcript.rs:159-166`) when provider active; `drop_transcribe`
     passes `settings.transcription` (fine; service ignores local selection in
     provider mode). Error mapping for provider errors.

### 9.5 Meetings

1. **`ChunkModel::transcribe_audible`** (`meeting/transcript.rs:677`):
   - Before shared-engine/local logic:
     ```rust
     if let Some(provider) = crate::cloud::active() {
         if !crate::cloud::ready() { return Ok(Chunked::Unavailable(eyre!(...))); }
         let language = self.language.clone().unwrap_or_else(|| self.selection.language.clone());
         return crate::cloud::transcribe_meeting_chunk(samples, &language, provider)
             .map(|text| Chunked::Done(SpokenTranscript { transcript: cloud_transcript(text, samples), speech_bounds }))
             .or_else(...); // map ProviderError to Err (retry) vs Unavailable (fatal)
     }
     ```
   - `speech_bounds` is computed earlier in `transcribe` (`:666-675`) using
     local Silero VAD; it stays.
   - Build `Transcript` with one segment covering the chunk if provider gives no
     timings; verify meeting consumers (`meeting/entry.rs`, Markdown, speaker
     attribution, echo suppression) accept segments without word timings.
   - `ChunkModel::in_language` / `self.language` still works for Transcribe
     again.
2. **Readiness gates** listed in §5: replace local checks with a shared
   `transcription_ready(&settings.transcription)` that returns
   `cloud::ready() || onboarding::model_ready(selection)` (or provider ready
   only; be careful: if provider active but misconfigured, should meetings fall
   back to local model if installed? Recommend no silent fallback: report
   provider not configured; or fallback to local only if explicitly designed.
   Simplest: provider active → require provider ready; local active → local
   checks).
3. `meeting.rs:930`/`:1279` finalization paths take `selection` from
   `transcription_selection()`; provider mode can still pass the local
   selection because `ChunkModel` ignores it when provider active; but the
   `is_installed` gates must not reject. `meeting/transcript.rs:1192` also
   reads `transcription_selection()` for `transcribe` gating; inspect.
4. **Meeting summary/model**: meeting "Transcribe again" menu/language choices
   (`meeting/retranscribe.rs:225`, `choices_for(selection.model)`) are
   local-model-specific. For v1, in provider mode use the provider's supported
   language set or simply allow Auto/configured language; ensure
   `retranscribe::start` doesn't reject provider mode at the `is_installed` gate
   or `choices_for`.
5. `control/meetings/import.rs` gate uses `selected_model_installed`; update to
   shared readiness. `meeting/recovery.rs::available` governs whether pending
   meetings retry automatically; update so provider mode recovery runs.

### 9.6 Startup / readiness / status

- Add one helper, e.g. in `desktop/onboarding.rs`:
  ```rust
  pub fn transcription_ready(selection: &TranscriptionSelection) -> bool {
      crate::cloud::ready() || model_ready(selection)
  }
  ```
  and use it at:
  - Linux `app.rs:796` and `:997` (after preparation; if provider active, skip
    local `model_ready` check; `start()` should not call `check_selected_model`).
  - Windows `app.rs:604 model_ready` (and `:613 check_selected_model` should
    not run in provider mode; `:632` start gate).
  - `control/host.rs:601` (`status` ready), `wait_for_model` (`:502`) if it
    applies, `hex status` model reporting.
  - `desktop/onboarding.rs::status` (`:1177-1179`) so
    `status(selection).transcription_model` is true in provider mode;
    `setup_settled` (`:1204`)/`launch_ready` (`:1216`) automatically follow.
    `Flow::update` (`:490-530`) then never returns `Effect::DownloadModel` in
    provider mode. Onboarding/tour (`rune_ui/onboarding.rs:47-91`) won't start
    or wait for a local model; `progress` should report ready.
  - Rune `general::missing_model` (`general.rs:242`) should return `None` in
    provider mode; `picker::selected_ready`/`ready` in provider mode should
    consider provider ready for onboarding/tour checks (or use the helper).
  - macOS `launch_ready` (`macos_rune.rs:353`, `macos_rune/runtime.rs:590`) and
    `macos_rune/control.rs:238,272,901` local readiness checks if macOS should
    support provider mode (the task emphasizes Linux/Windows; don't forget
    macOS compiles and uses same `AppSettings`; if provider mode is cross-OS,
    audit these too; if v1 Linux/Windows only, gate UI/setting by capability
    and keep macOS behavior unchanged).
- `hex model use/install` while provider active: decide (reject or switch
  `providers.active` to local). Recommend: `hex model use` sets active to local
  as part of selecting a local model (and similarly choosing a local model in
  the picker when provider active, if the local Speech model row remains
  visible). If provider mode is exclusive with local picker, hide/disable
  local picker in provider mode or make it switch back to Local.
- Status/JSON:
  - `control.rs:879 ModelReport` / `StatusReport` are `/control` JSON. Add
    provider fields (e.g. `provider: Option<{id,name,model}>`, and either keep
    `model` as local saved model or make it reflect active provider). Changing
    the meaning of existing `model.*` fields is a breaking `/control` change:
    bump `CONTROL_VERSION` (`src/control.rs:30`) if so; additive optional
    fields are safer. Update `control/cli/human.rs`/`status` printing and
    tests (`control.rs:1822+` etc.).
  - `capabilities()` (`local_api.rs:170-194`): add/keep `streams` based on mode;
    consider `provider`/`cloud` capability field if SDK should discover it
    (would be an additive API change; document).
  - `hex history`/History entry model label: provider label via
    `history::dictation_model`.
  - `hex transcribe`/API error codes/documentation: `docs/cli.md`,
    `docs/streams.md`, `site/public/docs` as applicable.

### 9.7 UI

- Add provider row(s) to General; maintain `rows_v2` group placement and
  search catalog. Minimal layout:
  - Row `transcription-provider` (Select: Local, OpenAI, Gemini, …) in the
    `transcription` group above Speech model. Choosing a provider sets
    `settings.providers.active`; choosing Local clears it.
  - In provider mode, show `provider-model` (value button opening a provider
    model picker; or reuse provider row's modal) and `provider-api-key` (key
    status + field/modal; store via `cloud::secrets::set_key`). Keep the existing
    `transcription` Speech model row only in local mode (or show it disabled
    with a note), so default scene/goldens for local mode are unchanged unless
    we always show the new provider row (they will change either way because
    the new row appears in default local mode; plan golden updates).
  - The provider select itself appears in default local mode, so `portal`,
    `mac-settings`, `windows-settings`, `mac-settings-rows*`, search catalog,
    accessibility and i18n tests all need updates. If we want zero default
    golden changes, gate the row behind a Labs feature (off by default) —
    consistent with `AGENTS.md` for new/unproven features and would keep all
    existing goldens/tests untouched until enabled. **Strong recommendation to
    discuss with lead**: add provider mode behind a Labs gate first, or accept
    broad golden/test updates. Given user asked for the feature, lead decides;
    the map flags the exact test/golden blast radius either way.
- New modal: `Modal::Provider` in `overlays.rs`; render in `rune_ui.rs:1624`
  area; on_close handling in `close_modal` (`:1153-1161`). Add scene(s) and
  accessibility test for dialog naming (`role=dialog`, modal state) mirroring
  `the_model_picker_is_a_named_modal_dialog` (`accessibility_tests.rs:349`).
- Key entry privacy: avoid exposing raw key in `TextInput`/a11y; see §7.3.
- Provider test button: if `hex provider test` (hinted in `cloud/audio.rs`)
  lands, route it through `Request`/host or run off-thread; do not perform
  network calls on Rune's UI thread.

---

## 10. Exact files/functions to touch (phased checklist)

### Phase A — cloud core (new; no behavior change)

- `src/main.rs`: `mod cloud;` (near `mod transcription;` line ~96).
- `src/cloud/mod.rs` (still missing): `ActiveProvider`, `apply`, `active`,
  `ready`, `model_label`, `transcribe_clip`/`finish_pending`, module
  declarations, error mapping.
- `src/cloud/gemini.rs` (referenced by `providers.rs`'s `Wire::Gemini` arm;
  still missing at time of writing).
- Existing and review-only unless gaps show up: `cloud/catalog.rs`
  (`ProviderId`, `ProviderInfo`, `ProviderSettings`, `label_for`),
  `cloud/http.rs` (net/multipart/redaction/timeouts), `cloud/providers.rs`
  (all wire adapters), `cloud/result.rs` (`CloudResult`), `cloud/audio.rs`,
  `cloud/secrets.rs`. Add loopback-HTTP tests for adapters/multipart/error
  mapping where they are not already covered.

### Phase B — settings/runtime

- `src/app_settings.rs`: `AppSettings.providers` field + `Default` + any
  helpers (`providers` structs could live in `src/app_settings/providers.rs`
  to keep `app_settings.rs` under cap); `apply_runtime_values` call
  `cloud::apply`.
- `src/app_settings/persistence.rs`: `apply_for_embedded_service_at` call
  `cloud::apply`; verify `update`/`merge` for map removals; backward-compat
  load test for old files.
- `src/control/settings/registry.rs`: key(s) for providers; `about` text;
  maybe `compat.rs::NEEDS` if OS-gated; `site/src/labs.json` only if Labs-gated.
- `src/control/settings.rs`: `every_persisted_setting_has_a_cli_key` (should
  pass once key added; extend tests for provider `set/get` and invalid values);
  `apply_all` if provider active/model needed; `hex settings` redaction if any
  secret ever enters settings.
- `src/policy.rs`: optional lock support; otherwise document.

### Phase C — dictation

- `src/transcription/engine.rs`: additive detached `PendingTranscript`
  constructor (`TranscriptionEngine::detached` or free `pending_from_work`).
  No changes to local command loop/slot semantics.
- `src/linux/dictation/finish.rs`: branch in `queue_clip`; shared helper for
  cloud clip pending.
- `src/linux/dictation.rs`: skip `LocalTranscriber::load` and use parked engine
  in provider mode (`:166-184`); branch `/dictations` `Effect::Finish` (`:767`);
  guard `engine.reload`/`start(next)` (`:588-596`); guard `capture_host` word
  chunks / `begin_stream` via helper.
- `src/linux/dictation_helpers.rs`: guard `stream_when_due` (`:159`).
- `src/windows/dictation.rs`: same as Linux (`:250-309`, `:491-500`, `:645-659`,
  `:1069`, `:1090`); Windows `finish.rs` branch in `queue_clip`.
- `src/dictation.rs`: optionally add a reusable `finish_pending` helper or
  provider guard helper; `begin_stream` itself can stay local (call sites
  guard).
- `src/history.rs`: `dictation_model` provider label (`:252`).
- `src/dictation/modes/output.rs:455`: no change if `dictation_model` handles it.

### Phase D — local API + service + CLI

- `src/transcription/service.rs`: provider branch in `prepare` (`:380`) and
  `transcribe` (`:496`); error variant/mapping; tests for prepare no-op and
  provider transcribe.
- `src/local_api.rs`: provider-aware readiness in `transcription_action`
  (`:1160-1163`); provider-aware `stream_engine`/`capabilities` (`:334-354`,
  `:170-194`); add `RequestAction::Transcribe` semantics or keep as is.
- `src/local_api/transcriptions.rs`: map any new service error variant in
  `transcription_error` (`:111-136`); status codes.
- `src/local_api/model_prepare.rs`: leave local; ensure provider mode doesn't
  hit it from CLI.
- `src/control/cli/transcribe.rs`: `prepare_job` (`:79-90`) provider model
  resolution; `run_pieces` (`:154-240`) provider query/no prepare; `refusal`
  (`:262-318`) provider error codes; tests.
- `src/control/cli/embedded.rs`: unchanged; embedded child gets provider via
  `apply_for_embedded_service_at`.
- `src/control/host.rs` / `src/control.rs`: `use_model`/`wait_for_model`/
  `status` provider behavior; `/control` version bump if shape changes.
- `src/history/recordings.rs`: `retranscribe` provider path/error describe
  (`:188-229`); if service branches, only error mapping/UI label changes.
- `src/transcription/file_transcript.rs`: skip local installed check in provider
  mode (`:159-166`); error mapping (`:306-323`); UI `rune_ui/drop_transcribe.rs`
  label/progress.
- `src/rune_ui/history.rs`: provider entry/label for Transcribe again
  (`:572-675`).

### Phase E — meetings

- `src/meeting/transcript.rs`: provider branch in `ChunkModel::transcribe_audible`
  (`:677-737`); helper for cloud `Transcript`.
- Readiness gates: `src/meeting.rs:490-497`, `meeting/import.rs:49-53`,
  `meeting/retranscribe.rs:225-235`, `meeting/recovery.rs:199-213,258-261`,
  `control/meetings/import.rs:36-47`; `meeting.rs:1280`.
- `src/meeting/transcript.rs:1192` selection read (inspect `transcribe` gating).
- Tests: existing meeting transcript tests use fakes (`ChunkTranscriber`);
  add provider-mode unit tests without network (fake provider/loopback).

### Phase F — readiness/status

- `src/desktop/onboarding.rs`: `transcription_ready` helper; `status` include
  provider; tests that default remains local.
- `src/linux/app.rs:782-801`, `:997`; `src/windows/app.rs:332,604,630-647`;
  `src/control/host.rs:601`; `src/linux/app/model.rs` `check_selected_model`
  path (skipped in provider mode).
- `src/rune_ui/general.rs:242 missing_model`, `picker::selected_ready`/
  `onboarding::progress`; `src/rune_ui/onboarding.rs:47-91`.
- `src/macos_rune.rs:353`, `macos_rune/runtime.rs:590`, `macos_rune/control.rs`
  readiness if provider cross-OS.
- `src/control.rs` `ModelReport`/`StatusReport` + human output (`control/cli/human.rs`)
  if status shows provider.

### Phase G — UI

- `src/rune_ui/providers.rs` (new): rows, provider modal content, key entry
  state, drafts/save.
- `src/rune_ui.rs`: `mod providers;`, `Ui` state if needed, include in
  `drafted_inner`/`drafts`/`save_drafts`, close-modal handling, render modal.
- `src/rune_ui/overlays.rs`: `Modal::Provider` (or equivalent).
- `src/rune_ui/general.rs`: provider row(s) in `basics_rows` (`:149-235`);
  `page_v2.rs` `GROUPS`/`search_copy`/`search_group`.
- `src/rune_ui/scenes.rs`: provider scenes; `tests.rs`/`panes.rs` goldens list.
- `src/rune_ui/find_popover/catalog.rs:250-300`: catalog entries matching new
  rows/titles/sections.
- `src/desktop/i18n.rs`: add new module(s) to `SOURCES` (`:715+`); add strings
  to `strings.rs` + `french.rs` + `portuguese.rs` + `russian.rs` +
  `hungarian.rs` + `turkish.rs` (and traditional derives).
- `src/rune_ui/accessibility_tests.rs`: new dialog/row tests if applicable.
- `tests/golden/`: regenerate after intended changes (`HEX_UPDATE_GOLDENS=1
  scripts/check rune_ui` on Linux; inspect every changed PNG).

---

## 11. Risks, pitfalls, and honest complexity

1. **Provider API heterogeneity is the real cost, not plumbing.** The seams are
   small; vendor adapters are not. OpenAI-compatible multipart (OpenAI/Groq/
   Mistral/xAI) share one shape, but Deepgram (raw WAV + async/JSON), AssemblyAI
   (upload → poll), ElevenLabs (multipart), Gemini (inline base64 / Files API)
   each differ. Need per-provider tests, auth/error semantics, model ids,
   language mapping, size/time limits (e.g. OpenAI 25 MB upload), retry/429
   handling, and timestamp support. Verify every endpoint/field against vendor
   docs; do not guess.
2. **API keys and privacy.** Keys in `settings.json` would leak: file is not
   owner-only by default (`durable::write`), `hex settings get/list` prints
   values, and logs must never include keys/audio/text. `cloud/secrets.rs`
   solves storage and env fallback, and `cloud/http.rs` redacts keys from
   provider error bodies (`providers.rs:89-109` calls `http::redact`); keep
   both invariants when adding `cloud/mod.rs`/UI. UI must not render a raw key
   in plain text or the accessibility tree if avoidable (see §7.3). Also make
   sure error messages never include request headers/URLs with query keys and
   logs never log bodies.
3. **Audio leaves the machine.** Dictation is currently local/privacy-first.
   Provider mode is opt-in and must be unmistakable in UI/History/status and
   docs; consider a one-time confirmation or Labs gate. History entries should
   say the provider used; ensure `HEX_RETAIN_DICTATION_AUDIO`/meeting audio
   policy still applies.
4. **No silent local-model fallback.** If provider is active and misconfigured
   (missing key/model/network), dictation must fail loudly (or retry), not
   silently transcribe locally or leave an empty paste. Decide and test
   provider errors end-to-end through `finish_pending` → output failure path;
   `hex transcribe` exit codes; meeting chunk `Unavailable` vs retry.
5. **Local-model side paths can still load.** In provider mode with no local
   model, these can trigger a local load/failure if not guarded: `begin_stream`
   / `begin_pause_chunks`, listener model swap/reload (`linux/dictation.rs:588`,
   `windows/dictation.rs:491`), `/dictations` finish, `capture_host/words`
   foreground, `TranscriptionService` shared/local paths, meeting shared-engine
   path, `/streams`, `TranscriptionPreparation` from `/models/{id}/prepare`,
   `hex model use/install`, `loopback` for `model_prepare`. Each is listed with
   a guard above; verify with a test that runs provider-only with no local model
   files and asserts no `LocalTranscriber::load` failure / no download (e.g.
   `HEX_NO_AUDIO` test, `found_models`/`models` empty dir).
6. **`TranscriptionEngine::start_parked` still seeds streaming from the model
   definition.** If any caller opens a stream in provider mode, the worker will
   try `self.model()` and load the local model. Guarding callers is mandatory;
   alternatively add a `start_detached`/null engine variant, but that widens the
   diff. Do not assume parked means "no load ever".
7. **Provider switch mid-flight.** Changing `providers.active` while a capture
   is recording/transcribing: `queue_clip` reads active at finish time, so a
   capture that began with local streaming can finish in the cloud (drop the
   stream) and vice versa. Switching provider→local when no local model is
   installed must not leave a running listener with a parked engine whose
   first local job fails; either stop/listen gate (set `ModelRequired`) or
   require local readiness. The simplest correct rule: **on any change of
   `providers.active` or provider readiness, restart the listener**
   (Linux `adopt_settings`, Windows `apply_settings`, macOS settings reload) —
   or explicitly branch in `dictation::run`'s settings handling. Restarting is
   acceptable for a mode switch (not a per-dictation path) and avoids stale
   `selection`/engine state.
8. **`hex settings` / `apply_all` / policy.** New nested settings need registry
   keys and parity test; `apply_all` treats `transcription.model`/`language`
   specially; `hex settings set providers ...` JSON is awkward; consider
   dedicated `hex provider` commands (the `audio.rs` comment hints at
   `hex provider test`). Enterprise policy locks don't cover providers; make a
   conscious choice.
9. **`/control` compatibility.** `ModelReport`/`StatusReport`/`capabilities` are
   versioned (`CONTROL_VERSION = 6`). Additive fields are safest; changing
   `model.name/id` to a provider string can break scripts/tests — add
   `provider` fields and bump if existing fields change meaning. Similarly
   `/transcriptions` response may add `provider`/`model`; keep `transcript` and
   `durationMs`.
10. **Local mode regression risk** is mostly from shared code touched for
    readiness/UI/settings: keep `providers.active=None` as the first branch in
    `transcription_ready`, `status`, `dictation_model`, UI rows, and service;
    add tests that default settings behavior (model download/onboarding,
    missing-model gating, `/transcriptions` 409, `hex transcribe` prepare flow,
    picker modal, goldens) is unchanged.
11. **Code-shape/i18n/golden blast radius.** Any always-visible General row
    changes `portal`/`mac-settings`/`windows-settings` goldens, search catalog
    tests, accessibility scene scans, and requires every new string translated
    in 10+ languages. A Labs-gated (off-by-default) provider UI keeps default
    scenes and most tests unchanged; if provider mode ships on by default in
    the UI, budget for goldens + translations + catalog + accessibility tests.
12. **Testing cloud paths without network.** Design base-URL injection before
    writing adapters; otherwise tests either hit real vendors or require
    brittle module hooks. Loopback servers in tests must run on a worker thread
    and be bounded (nextest timeouts); never make network-dependent tests
    default to real endpoints.
13. **`hex transcribe` chunking and provider limits.** It sends 30 s pieces;
    dictation clips can be long (`MAX_RECORDING_SAMPLES`), and `/transcriptions`
    accepts up to `MAX_AUDIO_BYTES` (check `local_api.rs` constant) — provider
    upload limits may be lower; split or reject clearly. WAV overhead per
    request is fine; base64 (~33%) for Gemini matters.
14. **URLs/docs copy.** `docs/streams.md` states `/streams` behavior; SDK/TypeScript
    and docs may assume local model/`model` query. Check `sdk/typescript` only
    if response/API changes affect it; changeset required for SDK user-facing
    changes.

**Complexity estimate**: the Hex-side plumbing (settings, readiness, service
branch, dictation finish helper, meetings branch, UI rows/modal, tests) is a
medium change spread across ~20 files, mostly thin branches; the provider
adapters + loopback test suite are the largest new code. Key risks are
un-guarded local-load paths (item 5/6), mode-switch state (7), and UI/test
blast radius (11).

---

## 12. Tests likely to fail / need updating when adding a General row

Run these first after UI/settings changes:

- `scripts/check control::settings` — `every_persisted_setting_has_a_cli_key`,
  `every_labs_feature_has_a_matching_bool_cli_key` (if Labs), settings value
  tests; add provider set/get tests.
- `scripts/check desktop::i18n` (or `every_translated_string_has_every_language`,
  `every_interface_string_has_every_language_table`,
  `every_lab_card_string_has_every_language`) — any new `tr` literal missing a
  language; new UI module missing from `SOURCES`.
- `scripts/check find_popover` / `every_settings_row_can_be_found_by_its_title_and_section`
  — new row missing catalog entry, wrong title/section (especially rows-v2
  group names).
- `scripts/check rune_ui` (or targeted filters) — 
  - `every_control_in_every_scene_has_a_name`,
  - `choices_name_what_they_choose_and_read_their_value` (asserts
    `transcription-control` label/value on `portal`),
  - `the_model_picker_is_a_named_modal_dialog` (if picker/modal changes),
  - `settings_switches_say_whether_they_are_on`,
  - `settings_rows_tests` geometry/search tests (`headings_sit_on_...`,
    `rows_keep_the_figma_rhythm...`, `search_finds_general_rows...`,
    `page_v2::tests`),
  - `goldens()` (`rune-portal-*`, `rune-mac-settings-*`,
    `rune-windows-settings-*`, `rune-mac-settings-rows-reset-*`,
    search/picker goldens as applicable),
  - `every_scene_stops_asking_for_frames_part_*` if animations/state change,
  - modal/sidebar tests if modal count changes.
- `scripts/check onboarding` / `desktop::onboarding` tests if readiness
  semantics change; default local tests must still pass.
- `scripts/check local_api` / `transcription::service` / `control::host` if
  `/transcriptions` readiness, `/streams` capabilities, or `hex status`
  change.
- `scripts/check meeting::` for meeting readiness changes; `control::meetings`
  import gates; `meeting::recovery`.
- `scripts/check history::recordings` and `file_transcript` if retranscribe /
  drop-transcribe behavior changes.
- `scripts/check control::cli`/`transcribe` if CLI error codes/options change.
- `python3 scripts/code-shape.py --check` — new modules must stay under 800
  non-test lines; existing files near limits must not cross thresholds.
- `cargo clippy --locked --bin hex -- -D warnings` and `cargo fmt --all --check`
  (part of `scripts/check`).

Useful commands:

```sh
scripts/check control::settings every_translated_string_has_every_language every_settings_row_can_be_found_by_its_title_and_section
scripts/check rune_ui
scripts/check desktop::onboarding local_api:: transcription::service
scripts/check meeting:: control::meetings
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo run -- app -- --snap /tmp/hex-general.png --scene portal
VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json cargo run -- app -- --snap /tmp/hex-provider.png --scene <new-provider-scene>
HEX_UPDATE_GOLDENS=1 scripts/check rune_ui   # Linux only; inspect and commit changed PNGs
python3 scripts/code-shape.py --check
```

`scripts/check` reruns fmt/code-shape/nix-pins before tests; with filters it
skips clippy (see `scripts/check`), so run a full `scripts/check` or clippy
separately before finishing. Use `cargo run -- status --json` / `hex status`
against a running Hex only in manual verification; automated tests should use
loopback fixtures and never live audio/displays.

---

## 13. Open decisions for the lead

1. **Labs gate or not**: `AGENTS.md` says new/unproven features land in Labs off
   by default. Gating provider mode behind a Labs feature avoids default
   golden/i18n/catalog churn and fits repo policy; not gating matches the
   direct product request. Decide before UI work; the settings key/parity and
   UI blast radius depend on it.
2. **Scope OSes**: Linux + Windows (per task) vs all OSes. The shared settings,
   `history::dictation_model`, control host status, and Rune UI are shared; macOS
   readiness (`launch_ready`, `macos_rune/control.rs`) should at least compile
   and not silently attempt a local model if provider settings are synced to a
   Mac. Recommend cross-OS provider support at the shared layer, even if UI
   ships behind Labs.
3. **Provider model selection UX**: separate provider modal vs extending the
   local Speech model picker. Separate modal/row is cleaner and preserves local
   picker tests; decide the exact General row layout before updating
   goldens/search tests.
4. **Keys**: confirm `cloud/secrets.rs` (`providers.json` + env) is the final
   contract; if product requires keys in `settings.json`, revisit privacy and
   CLI redaction (strongly not recommended).
5. **`/streams` in provider mode**: disable (recommended v1) vs `CloudEngine`
   windowed transcription vs provider-native WebSocket streaming (large).
6. **History/Meetings "again" with both local and cloud available**: v1
   provider-only in provider mode vs explicit backend per request. Explicit
   backend is a larger type change (`TranscriptionSelection`/service targets).
7. **`hex model use` under provider mode**: reject vs auto-switch to local.
   Prefer auto-switch to local + clear message, or reject with instructions,
   so `hex status` and dictation cannot disagree.
8. **Status/API shape**: additive provider fields vs changing `ModelReport.model`;
   decide `CONTROL_VERSION` bump and SDK/docs changes.
