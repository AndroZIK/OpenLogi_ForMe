use gpui::{Modifiers, TestAppContext, VisualTestContext, px, size};
use openlogi_core::config::UiScale;

use super::*;
use crate::services::assets::AssetResolver;
use crate::services::i18n::LOCALE_LOCK;
use crate::state::{ConfigPersistence, Sources};
use crate::windows::WindowRegistry;
use crate::windows::settings::{SettingsPage, open_at};

/// The Settings window on the Backup page, as a menu or the error screen opens it.
fn open_page(
    persistence: ConfigPersistence,
    scale: UiScale,
    cx: &mut TestAppContext,
) -> VisualTestContext {
    cx.update(|cx| {
        gpui_kit::init(cx);
        theme::register_builtin_themes(cx);
        let mut config = Config::default();
        config.app_settings.ui_scale = scale;
        let (commands, _) = tokio::sync::mpsc::unbounded_channel();
        let state = cx.new(|_| {
            AppState::new(Sources {
                persistence,
                ..Sources::in_memory(config, &AssetResolver::new(), commands)
            })
        });
        AppState::set_global(state, cx);
        open_at(SettingsPage::Backup, cx);
    });
    cx.run_until_parked();
    let handle = cx.update(|cx| cx.global::<WindowRegistry>().settings.handle().unwrap());
    let mut visual = VisualTestContext::from_window(handle.into(), cx);
    visual.simulate_resize(size(px(920.), px(640.)));
    draw(&mut visual);
    visual
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is on screen"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    draw(cx);
}

fn restore(file: &Path, cx: &mut VisualTestContext) {
    click("backup-restore", cx);
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
        Some(vec![file.to_path_buf()])
    });
    // The file is read on another thread's executor first.
    draw(cx);
    draw(cx);
}

fn set_smooth_scroll(enabled: bool, cx: &mut VisualTestContext) {
    cx.update(|_, cx| AppState::apply(cx, |state| state.commit_smooth_scroll(enabled)));
}

fn smooth_scroll(cx: &VisualTestContext) -> bool {
    cx.read(|cx| AppState::try_read(cx).unwrap().app_settings().smooth_scroll)
}

#[gpui::test]
fn a_saved_backup_is_restored_and_taken_back(cx: &mut TestAppContext) {
    let _locale = LOCALE_LOCK.lock().unwrap();
    for (locale, scale) in [("en", UiScale::Normal), ("ru", UiScale::ExtraLarge)] {
        rust_i18n::set_locale(locale);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mine.toml");
        let mut visual = open_page(ConfigPersistence::MemoryOnly, scale, cx);
        let cx = &mut visual;
        set_smooth_scroll(true, cx);

        click("backup-save", cx);
        cx.simulate_new_path_selection(|_| None);
        draw(cx);
        assert!(
            cx.debug_bounds("backup-outcome").is_none(),
            "a cancelled dialog says nothing"
        );
        click("backup-save", cx);
        cx.simulate_new_path_selection(|_| Some(file.clone()));
        draw(cx);
        assert!(
            Config::read_backup(&file)
                .unwrap()
                .app_settings
                .smooth_scroll
        );
        assert!(cx.debug_bounds("backup-outcome").is_some());
        assert!(cx.debug_bounds("backup-undo").is_none());

        set_smooth_scroll(false, cx);
        restore(&file, cx);
        assert!(smooth_scroll(cx), "the backup replaced the later change");

        click("backup-undo", cx);
        assert!(!smooth_scroll(cx), "Undo brings the later change back");
        assert!(cx.debug_bounds("backup-undo").is_none());

        std::fs::write(&file, "[package]\n").unwrap();
        restore(&file, cx);
        assert!(
            !smooth_scroll(cx),
            "a file that is no backup changes nothing"
        );
        assert!(cx.debug_bounds("backup-outcome").is_some());
        assert!(cx.debug_bounds("backup-undo").is_none());
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
    }
    rust_i18n::set_locale("en");
}

#[gpui::test]
fn settings_that_did_not_load_are_not_saved_as_a_backup(cx: &mut TestAppContext) {
    let _locale = LOCALE_LOCK.lock().unwrap();
    rust_i18n::set_locale("en");
    let mut visual = open_page(
        ConfigPersistence::ReadOnly("damaged".into()),
        UiScale::Normal,
        cx,
    );

    click("backup-save", &mut visual);

    assert!(!visual.did_prompt_for_new_path(), "no dialog opens");
    assert!(visual.debug_bounds("backup-outcome").is_some());
    visual.update(|window, _| window.remove_window());
}

#[test]
fn backups_are_named_by_date() {
    let name = suggested_name();
    let date = name
        .strip_prefix("OpenLogi-")
        .and_then(|rest| rest.strip_suffix(".toml"))
        .unwrap();
    assert!(date.parse::<jiff::civil::Date>().is_ok(), "{date}");
}
