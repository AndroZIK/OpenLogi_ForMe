//! Choosing a profile's application in the system file dialog, for programs the
//! installed-application catalog does not list.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, AsyncApp, PathPromptOptions, WeakEntity, Window};
use gpui_kit::component::popover::PopoverState;
use openlogi_core::app::{AppId, AppProfileKey};

use super::ProfileScopeActions;
use super::catalog::AppCatalogPicker;

/// Only Windows identifies an application by its executable file. macOS reports
/// a bundle identifier and Linux a window class, which a chosen file does not name.
/// Tests keep it on so that every host exercises the real picker row.
pub(super) const AVAILABLE: bool = cfg!(any(target_os = "windows", test));

/// Where Unreal Engine puts a packaged game's own executable, below its project
/// directory.
const UNREAL_BINARY_DIRS: [&str; 2] = ["Win64", "WinGDK"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum BrowseError {
    NotAnExecutable,
    DialogFailed,
}

/// An application the user chose by file.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ChosenApplication {
    /// The identifier the agent reports for the program while it is in front.
    pub(super) id: AppId,
    /// Names the executable rather than its path, so the profile still applies
    /// after an update or a move changes the directory.
    pub(super) key: AppProfileKey,
}

impl ChosenApplication {
    fn from_file(path: &Path) -> Result<Self, BrowseError> {
        let path = running_executable(path);
        let id = AppId::from(path.to_string_lossy().to_lowercase());
        let key = AppProfileKey::for_executable(&id).ok_or(BrowseError::NotAnExecutable)?;
        Ok(Self { id, key })
    }
}

/// The executable that will own the game's window.
///
/// A packaged Unreal Engine game has a small launcher beside its `Engine`
/// directory, which is the file people find first. It starts
/// `<project>\Binaries\<platform>\*-Shipping.exe`, and only that process is ever
/// in front. Anything but one clear candidate keeps the chosen file.
fn running_executable(chosen: &Path) -> PathBuf {
    unreal_game_executable(chosen).unwrap_or_else(|| chosen.to_path_buf())
}

fn unreal_game_executable(launcher: &Path) -> Option<PathBuf> {
    let root = launcher.parent()?;
    if !has_exe_extension(launcher) || !root.join("Engine").is_dir() {
        return None;
    }
    let mut games = entries(root)
        .flat_map(|project| UNREAL_BINARY_DIRS.map(|dir| project.join("Binaries").join(dir)))
        .flat_map(|binaries| entries(&binaries))
        .filter(|file| {
            has_exe_extension(file)
                && file.file_stem().is_some_and(|stem| {
                    stem.to_string_lossy().to_lowercase().ends_with("-shipping")
                })
        });
    let game = games.next()?;
    games.next().is_none().then_some(game)
}

/// Empty for anything that is not a readable directory.
fn entries(dir: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
}

fn has_exe_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension: &OsStr| extension.eq_ignore_ascii_case("exe"))
}

/// Ask for an application file and open its profile.
///
/// The popover stays open until an application is chosen, so that a cancelled
/// dialog returns to it and a rejected file is explained there.
pub(super) fn choose_application(
    actions: ProfileScopeActions,
    catalog: WeakEntity<AppCatalogPicker>,
    popover: WeakEntity<PopoverState>,
    window: &mut Window,
    cx: &mut App,
) {
    let chosen = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(tr!("profiles.choose_file_confirm")),
    });
    window
        .spawn(cx, async move |cx| {
            let result = match chosen.await {
                Ok(Ok(Some(paths))) => match paths.into_iter().next() {
                    Some(path) => resolve(path, cx).await,
                    None => return,
                },
                // Cancelled, or the window closed under the dialog.
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(error)) => {
                    tracing::warn!(%error, "could not open the application file dialog");
                    Err(BrowseError::DialogFailed)
                }
            };
            let finished = cx.update(|window, cx| match result {
                Ok(application) => {
                    actions.open_application(&application, cx);
                    popover
                        .update(cx, |state, cx| state.dismiss(window, cx))
                        .ok();
                }
                Err(error) => {
                    catalog
                        .update(cx, |catalog, cx| catalog.set_browse_error(error, cx))
                        .ok();
                }
            });
            if let Err(error) = finished {
                tracing::debug!(%error, "the window closed before an application was chosen");
            }
        })
        .detach();
}

/// Reads directories, which can be on a slow or sleeping disk.
async fn resolve(path: PathBuf, cx: &AsyncApp) -> Result<ChosenApplication, BrowseError> {
    cx.background_spawn(async move { ChosenApplication::from_file(&path) })
        .await
}

#[cfg(test)]
mod tests;
