//! Backup settings page: every setting to one file, and back from it.

use std::path::{Path, PathBuf};

use gpui::{AsyncApp, PathPromptOptions, WeakEntity};
use openlogi_core::config::{Config, RestoreError};

use super::assets::action_button;
use super::{
    App, AppContext as _, AppState, Context, Entity, Icon, InteractiveElement as _, ParentElement,
    SettingField, SettingGroup, SettingItem, SettingPage, SharedString, Styled, div, h_flex, theme,
};
use crate::ui::theme::Typography as _;

/// What the page says about the last thing it did.
#[derive(Default)]
pub(super) struct BackupPanel {
    outcome: Option<Outcome>,
}

enum Outcome {
    Saved {
        name: SharedString,
    },
    Restored {
        name: SharedString,
        /// The settings the backup replaced, for taking the restore back.
        previous: Option<Box<Config>>,
        /// Taking it back failed; the offer stays so it can be repeated.
        undo_failed: bool,
    },
    Undone,
    Failed(Failure),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    /// The system file dialog did not open.
    Dialog,
    /// The current settings could not be loaded, so there is nothing to save.
    NothingToSave,
    /// Writing the backup failed.
    Save,
    /// The chosen file could not be read.
    Unreadable,
    /// The chosen file holds something else, or is damaged.
    NotABackup,
    /// The chosen file comes from a newer version.
    Newer,
    /// The backup is fine, but the settings could not be replaced.
    Replace,
}

impl From<&RestoreError> for Failure {
    fn from(error: &RestoreError) -> Self {
        match error {
            RestoreError::Unreadable(_) => Self::Unreadable,
            RestoreError::NotABackup(_) => Self::NotABackup,
            RestoreError::Newer { .. } => Self::Newer,
        }
    }
}

impl Failure {
    fn message(self) -> SharedString {
        match self {
            Self::Dialog => tr!("backup.dialog_failed"),
            Self::NothingToSave => tr!("backup.nothing_to_save"),
            Self::Save => tr!("backup.save_failed"),
            Self::Unreadable => tr!("backup.file_unreadable"),
            Self::NotABackup => tr!("backup.file_not_a_backup"),
            Self::Newer => tr!("backup.file_newer"),
            Self::Replace => tr!("backup.restore_failed"),
        }
    }
}

pub(super) fn backup_page(panel: &Entity<BackupPanel>, cx: &App) -> SettingPage {
    let (save, restore) = (panel.clone(), panel.clone());
    let group = SettingGroup::new()
        .item(
            SettingItem::new(
                tr!("backup.save"),
                SettingField::render(move |_, _, cx| {
                    let panel = save.clone();
                    action_button(
                        "backup-save",
                        tr!("backup.save_button"),
                        theme::palette(cx),
                        move |cx| BackupPanel::save(&panel, cx),
                    )
                }),
            )
            .description(tr!("backup.save_description")),
        )
        .item(
            SettingItem::new(
                tr!("backup.restore"),
                SettingField::render(move |_, _, cx| {
                    let panel = restore.clone();
                    action_button(
                        "backup-restore",
                        tr!("backup.restore_button"),
                        theme::palette(cx),
                        move |cx| BackupPanel::restore(&panel, cx),
                    )
                }),
            )
            .description(tr!("backup.restore_description")),
        );
    let group = if panel.read(cx).outcome.is_some() {
        let panel = panel.clone();
        group.item(SettingItem::render(move |_, _, cx| {
            outcome_line(&panel, cx)
        }))
    } else {
        group
    };
    SettingPage::new(tr!("backup.backup"))
        .icon(Icon::empty().path("action-icons/save.svg"))
        .resettable(false)
        .group(group)
}

fn outcome_line(panel: &Entity<BackupPanel>, cx: &App) -> gpui::Div {
    let pal = theme::palette(cx);
    let line = h_flex().w_full().gap_3().items_center().text_caption();
    let Some(outcome) = &panel.read(cx).outcome else {
        return line;
    };
    let (color, text) = match outcome {
        Outcome::Saved { name } => (
            pal.text_primary,
            tr!("backup.saved", file => name.to_string()),
        ),
        Outcome::Restored {
            undo_failed: true, ..
        } => (pal.text_danger, Failure::Replace.message()),
        Outcome::Restored { name, .. } => (
            pal.text_primary,
            tr!("backup.restored", file => name.to_string()),
        ),
        Outcome::Undone => (pal.text_primary, tr!("backup.undone")),
        Outcome::Failed(failure) => (pal.text_danger, failure.message()),
    };
    let line = line.child(
        div()
            .debug_selector(|| "backup-outcome".into())
            .flex_1()
            .min_w_0()
            .text_color(color)
            .child(text),
    );
    if let Outcome::Restored {
        previous: Some(_), ..
    } = outcome
    {
        let panel = panel.clone();
        line.child(action_button(
            "backup-undo",
            tr!("common.undo"),
            pal,
            move |cx| BackupPanel::undo(&panel, cx),
        ))
    } else {
        line
    }
}

impl BackupPanel {
    fn finish(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        self.outcome = Some(outcome);
        // The page is drawn by the Settings view, which does not observe this.
        cx.refresh_windows();
    }

    fn save(panel: &Entity<Self>, cx: &mut App) {
        if settings_to_back_up(cx).is_none() {
            panel.update(cx, |panel, cx| {
                panel.finish(Outcome::Failed(Failure::NothingToSave), cx);
            });
            return;
        }
        let chosen = cx.prompt_for_new_path(&dialog_directory(), Some(&suggested_name()));
        let panel = panel.downgrade();
        cx.spawn(async move |cx| {
            let outcome = match chosen.await {
                Ok(Ok(Some(path))) => save_to(path, cx).await,
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => dialog_failed(&error),
            };
            report(&panel, outcome, cx);
        })
        .detach();
    }

    fn restore(panel: &Entity<Self>, cx: &mut App) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(tr!("common.open")),
        });
        let panel = panel.downgrade();
        cx.spawn(async move |cx| {
            let outcome = match chosen.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(path) => restore_from(path, cx).await,
                    None => return,
                },
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => dialog_failed(&error),
            };
            report(&panel, outcome, cx);
        })
        .detach();
    }

    fn undo(panel: &Entity<Self>, cx: &mut App) {
        let Some(Outcome::Restored {
            previous: Some(previous),
            ..
        }) = &panel.read(cx).outcome
        else {
            return;
        };
        let previous = Config::clone(previous);
        let undone = replace_settings(previous, cx).is_ok();
        panel.update(cx, |panel, cx| {
            if undone {
                panel.finish(Outcome::Undone, cx);
            } else if let Some(Outcome::Restored { undo_failed, .. }) = &mut panel.outcome {
                *undo_failed = true;
                cx.refresh_windows();
            }
        });
    }
}

fn dialog_failed(error: &anyhow::Error) -> Outcome {
    tracing::warn!(%error, "could not open the settings backup file dialog");
    Outcome::Failed(Failure::Dialog)
}

/// The window may have closed meanwhile; the work itself is done either way.
fn report(panel: &WeakEntity<BackupPanel>, outcome: Outcome, cx: &mut AsyncApp) {
    panel.update(cx, |panel, cx| panel.finish(outcome, cx)).ok();
}

fn settings_to_back_up(cx: &App) -> Option<Config> {
    AppState::try_read(cx).and_then(AppState::settings_to_back_up)
}

async fn save_to(path: PathBuf, cx: &mut AsyncApp) -> Outcome {
    // Read only now: the dialog can stay open while settings change.
    let Some(config) = cx.update(|cx| settings_to_back_up(cx)) else {
        return Outcome::Failed(Failure::NothingToSave);
    };
    let name = file_name(&path);
    let written = cx
        .background_spawn(async move { config.write_backup(&path) })
        .await;
    match written {
        Ok(()) => Outcome::Saved { name },
        Err(error) => {
            tracing::warn!(%error, "could not write the settings backup");
            Outcome::Failed(Failure::Save)
        }
    }
}

async fn restore_from(path: PathBuf, cx: &mut AsyncApp) -> Outcome {
    let name = file_name(&path);
    let read = cx
        .background_spawn(async move { Config::read_backup(&path) })
        .await;
    let config = match read {
        Ok(config) => config,
        Err(error) => {
            tracing::warn!(%error, "could not use the chosen settings backup");
            return Outcome::Failed(Failure::from(&error));
        }
    };
    match cx.update(|cx| replace_settings(config, cx)) {
        Ok(previous) => Outcome::Restored {
            name,
            previous: previous.map(Box::new),
            undo_failed: false,
        },
        Err(failure) => Outcome::Failed(failure),
    }
}

/// Returns the settings that were replaced.
fn replace_settings(config: Config, cx: &mut App) -> Result<Option<Config>, Failure> {
    let restored = openlogi_core::paths::config_path()
        .map_err(|error| error.to_string())
        .and_then(|path| {
            AppState::update(cx, |state, cx| {
                let restored = state
                    .restore_settings(&path, config)
                    .map_err(|error| error.to_string())?;
                restored.events.emit(cx);
                Ok(restored.previous)
            })
        });
    let previous = restored.map_err(|error| {
        tracing::warn!(error, "could not replace the settings");
        Failure::Replace
    })?;
    theme::apply_from_settings(None, cx);
    // Open windows take the interface scale when they draw.
    cx.refresh_windows();
    Ok(previous)
}

fn file_name(path: &Path) -> SharedString {
    path.file_name()
        .map_or_default(|name| name.to_string_lossy().into_owned())
        .into()
}

/// Dated, so the next backup does not ask to replace the previous one.
fn suggested_name() -> String {
    format!("OpenLogi-{}.toml", jiff::ZonedDateTime::now().date())
}

/// Windows reopens its dialogs where the last one was used, but only when no
/// folder is set.
fn dialog_directory() -> PathBuf {
    if cfg!(target_os = "windows") {
        return PathBuf::new();
    }
    let Ok(home) = openlogi_core::paths::home_dir() else {
        return PathBuf::new();
    };
    let documents = home.join("Documents");
    if documents.is_dir() { documents } else { home }
}

#[cfg(test)]
mod tests;
