//! Settings › General › Cloud transcription: pick the local speech model or a
//! cloud provider, its model, and its API key.
//!
//! The provider and model live in `settings.providers` and save at once
//! through [`Ui::update`]. An API key never enters `settings.json`: the key
//! row saves it through `crate::cloud` into the owner-only `providers.json`,
//! and only ever shows whether one is set. Fixtures keep a key in memory, so
//! a snapshot never reads or writes the data folder.

use std::collections::BTreeSet;

use rune::{Color, El, TextEdit, Tx, edit_access, row};
use rune_kit::TextInput;

use super::super::Menu;
use super::super::Ui;
use super::super::controls::{
    ButtonKind, CardRow, Paint, PushSize, icon_described_row, icon_row, note,
};
use super::super::icons::{CLOUD, KEY, LINK, WAVE};
use super::super::lists::row_button;
use super::{pick_select, quiet_select};
use crate::cloud::{KeyStatus, ProviderId, ProviderSettings};
use crate::desktop::i18n::{tr, tr_fill, tr_named};

/// The draft API key field and the saved state of Custom's text fields.
pub(in crate::rune_ui) struct ProviderEditor {
    /// The key being typed; never the saved key, and cleared once saved.
    key: TextEdit,
    custom_base_url: TextEdit,
    custom_model: TextEdit,
    base_synced: bool,
    model_synced: bool,
    /// The settings the Custom fields were last synced from.
    baseline: ProviderSettings,
    /// Keys entered in a fixture: shown as saved, never written.
    fixture_keys: BTreeSet<ProviderId>,
    /// The provider whose last key save or remove failed, and why.
    key_error: Option<(ProviderId, String)>,
}

impl ProviderEditor {
    pub(in crate::rune_ui) fn new(providers: &ProviderSettings) -> Self {
        let mut editor = Self {
            key: TextEdit::default(),
            custom_base_url: TextEdit::default(),
            custom_model: TextEdit::default(),
            base_synced: false,
            model_synced: false,
            baseline: ProviderSettings::default(),
            fixture_keys: BTreeSet::new(),
            key_error: None,
        };
        editor.sync(providers);
        editor
    }

    /// Follows the saved Custom fields when they change elsewhere (another
    /// window, `hex settings set`), unless the field holds typing that hasn't
    /// been saved yet.
    pub(in crate::rune_ui) fn sync(&mut self, providers: &ProviderSettings) {
        let base_dirty = self.base_synced
            && self.custom_base_url.text.trim()
                != self
                    .baseline
                    .custom_base_url
                    .as_deref()
                    .unwrap_or("")
                    .trim();
        if !self.base_synced || !base_dirty {
            self.custom_base_url =
                TextEdit::new(providers.custom_base_url.clone().unwrap_or_default());
            self.base_synced = true;
        }
        let model_dirty = self.model_synced
            && self.custom_model.text.trim()
                != self.baseline.custom_model.as_deref().unwrap_or("").trim();
        if !self.model_synced || !model_dirty {
            self.custom_model = TextEdit::new(providers.custom_model.clone().unwrap_or_default());
            self.model_synced = true;
        }
        self.baseline = providers.clone();
    }

    /// The Custom fields as `settings.providers` should hold them once typing
    /// pauses.
    pub(in crate::rune_ui) fn project(&self, providers: &mut ProviderSettings) {
        if self.base_synced {
            let base = self.custom_base_url.text.trim();
            providers.custom_base_url = (!base.is_empty()).then(|| base.to_owned());
        }
        if self.model_synced {
            let model = self.custom_model.text.trim();
            providers.custom_model = (!model.is_empty()).then(|| model.to_owned());
        }
    }

    /// Marks a key as saved in a fixture, for the provider scenes.
    pub(in crate::rune_ui) fn fixture_key(&mut self, provider: ProviderId) {
        self.fixture_keys.insert(provider);
    }

    fn reset_key_input(&mut self) {
        self.key = TextEdit::default();
    }

    fn error_for(&self, provider: ProviderId) -> Option<&str> {
        self.key_error
            .as_ref()
            .filter(|(failed, _)| *failed == provider)
            .map(|(_, error)| error.as_str())
    }
}

/// Whether `provider` has a key: the private file and environment live, and
/// the fixture's in-memory keys for snapshots and tests.
fn key_status(ui: &Ui, provider: ProviderId) -> KeyStatus {
    if ui.live() {
        crate::cloud::key_status(provider)
    } else {
        KeyStatus {
            saved: ui.providers.fixture_keys.contains(&provider),
            environment: false,
        }
    }
}

/// The provider row, then the active provider's model and key rows (and
/// Custom's base URL). The local Speech model row is hidden while a provider
/// is active, so nothing here asks for a local model.
pub(super) fn rows(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> Vec<CardRow> {
    let mut rows = vec![provider_row(ui, p, layer)];
    if let Some(provider) = ui.settings.providers.active {
        if provider == ProviderId::Custom {
            rows.push(base_url_row(ui, p));
        }
        rows.push(model_row(ui, p, provider, layer));
        rows.push(key_row(ui, p, provider));
        if let Some(error) = ui.providers.error_for(provider) {
            rows.push(note("transcription-provider-key-error", error, p.danger()).into());
        }
    }
    rows
}

fn provider_row(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> CardRow {
    let labels: Vec<&'static str> = std::iter::once(tr("On this device"))
        .chain(ProviderId::ALL.iter().map(|provider| provider.info().name))
        .collect();
    let selected = ui
        .settings
        .providers
        .active
        .and_then(|active| {
            ProviderId::ALL
                .iter()
                .position(|provider| *provider == active)
        })
        .map_or(0, |index| index + 1);
    let control = pick_select(
        ui,
        p,
        "transcription-provider",
        tr("Transcription provider"),
        labels,
        selected,
        move |ui, index| {
            let active = index
                .checked_sub(1)
                .and_then(|index| ProviderId::ALL.get(index).copied());
            if ui.settings.providers.active == active {
                return;
            }
            ui.update(|settings| settings.providers.active = active);
            ui.providers.reset_key_input();
            ui.providers.sync(&ui.settings.providers);
        },
        layer,
    );
    let (copy, tone) = provider_description(ui, p);
    icon_described_row(
        p,
        "transcription-provider",
        &CLOUD,
        tr("Transcription provider"),
        Some((copy, tone)),
        control,
    )
    .into()
}

/// What the provider row says under its name: where dictation is transcribed,
/// and what is needed before it can run.
fn provider_description(ui: &Ui, p: Paint) -> (String, Color) {
    let Some(provider) = ui.settings.providers.active else {
        return (tr("Audio stays on this computer").to_owned(), p.muted());
    };
    let name = provider.info().name;
    let status = key_status(ui, provider);
    if provider == ProviderId::Custom {
        if ui.settings.providers.setup_problem().is_some() {
            return (
                tr_named(
                    "Add a base URL and model to use {provider}. Audio is sent there instead of using the local speech model.",
                    &[("provider", name)],
                ),
                p.warning(),
            );
        }
        if status.present() {
            return (
                tr_named(
                    "Uses your API key; audio is sent to {provider} instead of using the local speech model.",
                    &[("provider", name)],
                ),
                p.muted(),
            );
        }
        return (
            tr_fill(
                "Audio is sent to {} instead of using the local speech model.",
                name,
            ),
            p.muted(),
        );
    }
    if status.present() {
        (
            tr_named(
                "Uses your API key; audio is sent to {provider} instead of using the local speech model.",
                &[("provider", name)],
            ),
            p.muted(),
        )
    } else {
        (
            tr_named(
                "Add an API key to use {provider}. Audio is sent there instead of using the local speech model.",
                &[("provider", name)],
            ),
            p.warning(),
        )
    }
}

/// The model a known provider sends, picked from the catalog's curated list.
fn model_row(ui: &Ui, p: Paint, provider: ProviderId, layer: &mut Vec<El>) -> CardRow {
    if provider == ProviderId::Custom {
        let field = TextInput::new(&ui.providers.custom_model)
            .label(tr("Model"))
            .placeholder(tr("e.g. whisper-1"))
            .width(Some(240.0))
            .on_edit(edit_access(|ui: &mut Ui| &mut ui.providers.custom_model))
            .build(p.k)
            .key("transcription-provider-model-input");
        return icon_row(
            p,
            "transcription-provider-model",
            &WAVE,
            tr("Model"),
            Some(tr("The model id the endpoint expects")),
            field,
        )
        .into();
    }
    let info = provider.info();
    let current = ui.settings.providers.model_for(provider);
    let mut labels: Vec<String> = info
        .models
        .iter()
        .map(|model| (*model).to_owned())
        .collect();
    let mut selected = labels
        .iter()
        .position(|model| *model == current)
        .unwrap_or(0);
    // A model saved elsewhere (CLI, another build) still shows as the choice.
    if !current.is_empty() && !labels.contains(&current) {
        labels.push(current.clone());
        selected = labels.len() - 1;
    }
    let choices = labels.clone();
    let control = quiet_select(
        ui,
        p,
        Menu::Pick("transcription-provider-model"),
        "transcription-provider-model-control".to_owned(),
        tr("Model"),
        labels,
        selected,
        move |ui, index| {
            let Some(model) = choices.get(index).cloned() else {
                return;
            };
            if ui.settings.providers.active == Some(provider) {
                ui.update(|settings| {
                    settings.providers.models.insert(provider, model);
                });
            }
        },
        layer,
    );
    icon_row(
        p,
        "transcription-provider-model",
        &WAVE,
        tr("Model"),
        None,
        control,
    )
    .into()
}

/// Custom's endpoint, up to `/v1`; its `/audio/transcriptions` is appended.
fn base_url_row(ui: &Ui, p: Paint) -> CardRow {
    let field = TextInput::new(&ui.providers.custom_base_url)
        .label(tr("Base URL"))
        .placeholder(tr("e.g. https://api.example.com/v1"))
        .width(Some(260.0))
        .on_edit(edit_access(|ui: &mut Ui| &mut ui.providers.custom_base_url))
        .build(p.k)
        .key("transcription-provider-base-url-input");
    icon_row(
        p,
        "transcription-provider-base-url",
        &LINK,
        tr("Base URL"),
        Some(tr("Up to /v1; Hex appends /audio/transcriptions")),
        field,
    )
    .into()
}

/// The key's state and an empty, masked field to replace it. A saved key is
/// never read back into the field.
fn key_row(ui: &Ui, p: Paint, provider: ProviderId) -> CardRow {
    let status = key_status(ui, provider);
    let detail = if status.saved {
        tr("Saved")
    } else if status.environment {
        tr("From your environment")
    } else {
        tr("Not set")
    };
    let empty = ui.providers.key.text.trim().is_empty();
    let field = TextInput::new(&ui.providers.key)
        .secure()
        .label(tr("API key"))
        .placeholder(tr("Paste your API key"))
        .width(Some(200.0))
        .on_edit(edit_access(|ui: &mut Ui| &mut ui.providers.key))
        .on_submit(move |ui: &mut Ui, _: &mut Tx| save_key(ui, provider))
        .build(p.k)
        .key("transcription-provider-key-input");
    let save = row_button_enabled(
        p,
        "transcription-provider-key-save",
        tr("Save"),
        !empty,
        move |ui, _| save_key(ui, provider),
    );
    let mut controls = row()
        .key("transcription-provider-key-controls")
        .gap(8.0)
        .center_y()
        .child(field)
        .child(save);
    if status.saved {
        controls = controls.child(row_button(
            p,
            "transcription-provider-key-remove",
            tr("Remove"),
            ButtonKind::Secondary,
            move |ui, _| forget_key(ui, provider),
        ));
    }
    icon_described_row(
        p,
        "transcription-provider-key",
        &KEY,
        tr("API key"),
        Some((detail.to_owned(), p.muted())),
        controls,
    )
    .into()
}

/// A row-height button that stays put but can't be pressed while `enabled` is
/// false, so Save with nothing typed never silently does nothing.
fn row_button_enabled(
    p: Paint,
    key: &str,
    label: &str,
    enabled: bool,
    press: impl Fn(&mut Ui, &mut Tx) + 'static,
) -> El {
    rune_kit::Button::new(label)
        .variant(rune_kit::ButtonVariant::Neutral)
        .disabled(!enabled)
        .on_press(press)
        .build_small_push(p.k)
        .key(key)
}

/// Saves the typed key through `crate::cloud`; fixtures remember it in memory
/// so they never write `providers.json`.
fn save_key(ui: &mut Ui, provider: ProviderId) {
    let key = ui.providers.key.text.trim().to_owned();
    if key.is_empty() {
        return;
    }
    let result = if ui.live() {
        crate::cloud::save_key(provider, &key)
    } else {
        ui.providers.fixture_keys.insert(provider);
        Ok(())
    };
    match result {
        Ok(()) => {
            ui.providers.key = TextEdit::default();
            ui.providers.key_error = None;
        }
        Err(error) => ui.providers.key_error = Some((provider, error)),
    }
}

/// Forgets the saved key; an environment fallback still applies.
fn forget_key(ui: &mut Ui, provider: ProviderId) {
    let result = if ui.live() {
        crate::cloud::forget_key(provider)
    } else {
        ui.providers.fixture_keys.remove(&provider);
        Ok(())
    };
    match result {
        Ok(()) => ui.providers.key_error = None,
        Err(error) => ui.providers.key_error = Some((provider, error)),
    }
}
