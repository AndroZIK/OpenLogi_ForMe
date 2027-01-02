use std::fs;
use std::path::{Path, PathBuf};

use gpui::{
    AppContext as _, Context, Entity, IntoElement, Modifiers, ParentElement as _, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div,
};
use openlogi_core::app::{AppAliases, AppId, AppProfileKey, profile_applies_to};
use openlogi_core::binding::{Action, ButtonId};
use openlogi_core::config::{Config, ConfigKey};

use super::{BrowseError, ChosenApplication};
use crate::features::profiles::{
    AppCatalogPicker, ProfileIconCache, action_ring_profile_scope_bar, button_profile_scope_bar,
};
use crate::services::assets::AssetResolver;
use crate::services::i18n::LOCALE_LOCK;
use crate::state::tests::{KNOWN_MOUSE_KEY, direct_inventory};
use crate::state::{AppState, Sources};

fn touch(path: PathBuf) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, []).unwrap();
    path
}

/// What `openlogi-hook` reports for a process running `path`.
fn foreground_id(path: &Path) -> AppId {
    path.to_string_lossy().to_lowercase().into()
}

fn chosen_key(path: &Path) -> String {
    ChosenApplication::from_file(path).unwrap().key.to_string()
}

#[test]
fn a_chosen_program_matches_the_process_it_starts() {
    let dir = tempfile::tempdir().unwrap();
    let game = touch(dir.path().join("Ведьмак 3").join("Witcher3.EXE"));
    let chosen = ChosenApplication::from_file(&game).unwrap();
    assert_eq!(chosen.id, foreground_id(&game));
    assert_eq!(chosen.key, "exe:witcher3.exe".into());
    assert!(profile_applies_to(
        &chosen.key,
        &AppAliases::default(),
        &foreground_id(&game)
    ));
}

#[test]
fn a_file_that_is_not_a_program_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    for name in ["Game.url", "game", "game.exe.bak"] {
        let file = touch(dir.path().join(name));
        assert_eq!(
            ChosenApplication::from_file(&file),
            Err(BrowseError::NotAnExecutable),
            "{name}"
        );
    }
}

#[test]
fn an_unreal_launcher_resolves_to_the_game_it_starts() {
    for platform in ["Win64", "WinGDK"] {
        let dir = tempfile::tempdir().unwrap();
        let launcher = touch(dir.path().join("Game.exe"));
        let binaries = dir.path().join("Project/Binaries").join(platform);
        let shipping = touch(binaries.join(format!("Project-{platform}-Shipping.exe")));
        touch(binaries.join("CrashReporter.exe"));
        assert_eq!(chosen_key(&launcher), "exe:game.exe", "no Engine directory");

        touch(
            dir.path()
                .join("Engine/Binaries/Win64/CrashReportClient.exe"),
        );
        let expected = format!("exe:project-{}-shipping.exe", platform.to_lowercase());
        assert_eq!(chosen_key(&launcher), expected);
        assert_eq!(chosen_key(&shipping), expected, "chosen directly");

        touch(
            dir.path()
                .join("Other/Binaries/Win64/Other-Win64-Shipping.exe"),
        );
        assert_eq!(chosen_key(&launcher), "exe:game.exe", "two candidates");
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Editor {
    Buttons,
    Ring,
}

impl Editor {
    fn id_base(self) -> &'static str {
        match self {
            Self::Buttons => "button-profile",
            Self::Ring => "action-ring-profile",
        }
    }

    fn editing(self, cx: &VisualTestContext) -> Option<AppProfileKey> {
        cx.read(|cx| {
            let state = AppState::try_read(cx).unwrap();
            match self {
                Self::Buttons => state.editing_app(),
                Self::Ring => state.editing_action_ring_app(),
            }
            .cloned()
        })
    }
}

struct Bar {
    editor: Editor,
    icons: ProfileIconCache,
    catalog: Entity<AppCatalogPicker>,
}

impl Render for Bar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let bar = match self.editor {
            Editor::Buttons => button_profile_scope_bar,
            Editor::Ring => action_ring_profile_scope_bar,
        };
        div()
            .size_full()
            .children(bar(&self.icons, &self.catalog, cx))
    }
}

fn open_bar(
    editor: Editor,
    config: Config,
    cx: &mut TestAppContext,
) -> (Entity<Bar>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let (commands, _) = tokio::sync::mpsc::unbounded_channel();
        let state = cx.new(|_| {
            AppState::new(Sources {
                inventories: &[direct_inventory([0xa3, 0x93, 0xca, 0xe0].into())],
                ..Sources::in_memory(config, &AssetResolver::new(), commands)
            })
        });
        AppState::set_global(state, cx);
    });
    cx.add_window_view(move |window, cx| {
        let icons = ProfileIconCache::default();
        let catalog = cx.new(|cx| AppCatalogPicker::new(icons.clone(), window, cx));
        Bar {
            editor,
            icons,
            catalog,
        }
    })
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    // The popup captures its anchor first and paints on the following frame.
    for _ in 0..2 {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }
}

fn click(selector: String, cx: &mut VisualTestContext) {
    draw(cx);
    let bounds = cx
        .debug_bounds(Box::leak(selector.into_boxed_str()))
        .expect("the control is on screen");
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn popover_is_open(editor: Editor, cx: &mut VisualTestContext) -> bool {
    draw(cx);
    let selector = format!("{}:choose-application-file", editor.id_base());
    cx.debug_bounds(Box::leak(selector.into_boxed_str()))
        .is_some()
}

fn choose(editor: Editor, file: Option<PathBuf>, cx: &mut VisualTestContext) {
    click(format!("{}:choose-application-file", editor.id_base()), cx);
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
        file.map(|file| vec![file])
    });
    draw(cx);
}

#[gpui::test]
fn choosing_a_file_opens_a_profile_that_applies_in_that_program(cx: &mut TestAppContext) {
    let _locale = LOCALE_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let game = touch(dir.path().join("Portable").join("Game.exe"));
    let (_, cx) = open_bar(Editor::Buttons, Config::default(), cx);
    click("button-profile:add-app-profile".into(), cx);
    choose(Editor::Buttons, Some(game.clone()), cx);

    assert_eq!(Editor::Buttons.editing(cx), Some("exe:game.exe".into()));
    assert_eq!(Editor::Ring.editing(cx), None, "the other editor stays put");
    assert!(!popover_is_open(Editor::Buttons, cx));

    cx.update(|_, cx| {
        AppState::apply(cx, |state| {
            state.commit_binding(ButtonId::Back, Action::Undo)
        });
        let state = AppState::try_read(cx).unwrap();
        assert_eq!(
            state.button_profile_for(&foreground_id(&game)),
            Some(&"exe:game.exe".into()),
            "the saved profile is the one the agent selects for the process"
        );
    });
}

#[gpui::test]
fn choosing_a_file_opens_the_profile_that_already_covers_it(cx: &mut TestAppContext) {
    let _locale = LOCALE_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let game = touch(dir.path().join("Game.exe"));
    // The installed-application catalog saves profiles under the full path.
    let saved = AppProfileKey::from(&foreground_id(&game));
    let mut config = Config::default();
    config.edit_device(&ConfigKey::legacy_model(KNOWN_MOUSE_KEY), |device| {
        device.set_per_app_binding(&saved, ButtonId::Back, Some(Action::Undo));
    });
    let (_, cx) = open_bar(Editor::Buttons, config, cx);
    click("button-profile:add-app-profile".into(), cx);
    choose(Editor::Buttons, Some(game), cx);
    assert_eq!(Editor::Buttons.editing(cx), Some(saved));
}

#[gpui::test]
fn a_cancelled_or_rejected_choice_keeps_the_picker_and_the_profile(cx: &mut TestAppContext) {
    let _locale = LOCALE_LOCK.lock().unwrap();
    let dir = tempfile::tempdir().unwrap();
    let text = touch(dir.path().join("readme.txt"));
    let game = touch(dir.path().join("Game.exe"));
    let (bar, cx) = open_bar(Editor::Ring, Config::default(), cx);
    let error = |cx: &VisualTestContext| cx.read(|cx| bar.read(cx).catalog.read(cx).browse_error());
    click("action-ring-profile:add-app-profile".into(), cx);

    choose(Editor::Ring, Some(text), cx);
    assert_eq!(error(cx), Some(BrowseError::NotAnExecutable));
    assert!(popover_is_open(Editor::Ring, cx));

    choose(Editor::Ring, None, cx);
    assert_eq!(error(cx), None, "a new attempt drops the old message");
    assert!(popover_is_open(Editor::Ring, cx));
    assert_eq!(Editor::Ring.editing(cx), None);

    choose(Editor::Ring, Some(game), cx);
    assert_eq!(Editor::Ring.editing(cx), Some("exe:game.exe".into()));
    assert_eq!(Editor::Buttons.editing(cx), None);
}

#[gpui::test]
fn the_games_profile_is_offered_until_it_is_there(cx: &mut TestAppContext) {
    let _locale = LOCALE_LOCK.lock().unwrap();
    let row = "button-profile:catalog-app:category:games";
    let (_, cx) = open_bar(Editor::Buttons, Config::default(), cx);
    click("button-profile:add-app-profile".into(), cx);
    click(row.into(), cx);
    assert_eq!(Editor::Buttons.editing(cx), Some(AppProfileKey::games()));
    assert_eq!(Editor::Ring.editing(cx), None);
    cx.read(|cx| {
        let overrides = AppState::try_read(cx).unwrap().editing_app_overrides();
        assert_eq!(overrides.map(std::collections::BTreeMap::len), Some(3));
    });

    click("button-profile:add-app-profile".into(), cx);
    assert!(popover_is_open(Editor::Buttons, cx));
    assert!(cx.debug_bounds(row).is_none());
}
