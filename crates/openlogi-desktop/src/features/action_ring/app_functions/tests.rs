use std::collections::{BTreeMap, HashSet};

use gpui::{AppContext as _, Modifiers, TestAppContext, VisualTestContext, px, size};
use openlogi_core::config::Config;

use super::super::photoshop::NEW_LAYER;
use super::*;
use crate::features::action_ring::ActionRingPanel;

const RESOLVE: &str = r"c:\program files\blackmagic design\davinci resolve\resolve.exe";
const FIGMA: &str = r"c:\users\me\appdata\local\figma\app-126.9.13\figma.exe";
const PHOTOSHOP: &str = r"c:\program files\adobe\adobe photoshop 2026\photoshop.exe";

fn ring_action(action: Action) -> RingAction {
    RingAction::new(action).expect("a valid ring action")
}

#[test]
fn every_function_is_a_distinct_named_shortcut() {
    let mut chords = HashSet::new();
    let mut names = HashSet::new();
    for (app, function) in APPS
        .into_iter()
        .flat_map(|app| app.functions().map(move |function| (app.id, function)))
    {
        assert!(chords.insert((app, function.action())), "{function:?}");
        assert!(names.insert((app, function.name_key)), "{function:?}");
        assert_ne!(
            rust_i18n::t!(function.name_key, locale = "en"),
            function.name_key,
            "{function:?} has no name"
        );
    }
}

#[test]
fn a_stored_function_survives_the_config_file_and_a_language_change() {
    for (app, function) in APPS
        .into_iter()
        .flat_map(|app| app.functions().map(move |function| (app, function)))
    {
        let russian = rust_i18n::t!(function.name_key, locale = "ru").into_owned();
        let entry = ActionRingEntry::presented(
            ring_action(function.action()),
            Some(function.icon),
            Some(russian),
        );
        let text = toml::to_string(&entry).expect("serializes");
        let read: ActionRingEntry = toml::from_str(&text).expect("deserializes");
        assert_eq!(read, entry);
        assert_eq!(app.function_of(&read), Some(function));
        assert_eq!(
            replacement(&read, ring_action(Action::Copy)),
            ActionRingEntry::new(ring_action(Action::Copy)),
            "{function:?} leaves something behind"
        );
    }
}

#[test]
fn replacing_a_function_drops_its_name_and_icon() {
    let replaced = replacement(&NEW_LAYER.entry(), ring_action(Action::Copy));
    assert_eq!(replaced, ActionRingEntry::new(ring_action(Action::Copy)));

    // An icon the user chose for the slot is theirs.
    let (_, _, label) = NEW_LAYER.entry().into_parts();
    let restyled = ActionRingEntry::presented(
        ring_action(NEW_LAYER.action()),
        Some(ActionRingIcon::Heart),
        label,
    );
    let replaced = replacement(&restyled, ring_action(Action::Copy));
    assert_eq!(replaced.custom_icon(), Some(ActionRingIcon::Heart));
    assert_eq!(replaced.custom_label(), None);
}

#[test]
fn replacing_a_hand_named_shortcut_keeps_its_name_and_icon() {
    let own = ActionRingEntry::presented(
        ring_action(NEW_LAYER.action()),
        Some(ActionRingIcon::Star),
        Some("My layer".into()),
    );
    let replaced = replacement(&own, ring_action(Action::Copy));
    assert_eq!(replaced.custom_icon(), Some(ActionRingIcon::Star));
    assert_eq!(replaced.custom_label(), Some("My layer"));
}

#[test]
fn only_photoshop_itself_is_a_photoshop_profile() {
    #[derive(serde::Deserialize)]
    struct Apps {
        apps: AppAliases,
    }
    let Apps { apps } = toml::from_str(concat!(
        "[apps.editor]\n",
        "macos = \"com.adobe.Photoshop\"\nlinux = \"photoshop.exe\"\n",
        "windows = \"c:\\\\ps\\\\photoshop.exe\"\n",
    ))
    .expect("alias table");
    for key in [
        PHOTOSHOP,
        r"D:\Adobe\Photoshop.exe",
        "exe:photoshop.exe",
        "com.adobe.Photoshop",
        "app:editor",
    ] {
        assert!(
            photoshop::APP.applies_to_profile(&key.into(), &apps),
            "{key}"
        );
    }
    for key in [
        r"c:\program files\adobe\adobe photoshop 2026\sniffer.exe",
        r"c:\photoshop.exe\other.exe",
        "exe:photoshopelements.exe",
        "com.apple.Safari",
    ] {
        assert!(
            !photoshop::APP.applies_to_profile(&key.into(), &apps),
            "{key}"
        );
    }
}

fn draw(cx: &mut VisualTestContext) {
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn open_panel(cx: &mut TestAppContext) -> &mut VisualTestContext {
    cx.update(gpui_kit::init);
    cx.update(|cx| {
        let state = cx.new(|_| {
            crate::state::tests::state_with_inventory(
                Config::default(),
                &[crate::state::tests::direct_inventory(
                    [0xa3, 0x93, 0xca, 0xe0].into(),
                )],
            )
            .0
        });
        AppState::set_global(state, cx);
    });
    let (_, cx) = cx.add_window_view(|_, cx| ActionRingPanel::new(cx));
    cx.simulate_resize(size(px(1200.), px(1000.)));
    draw(cx);
    cx
}

fn open_profile(app: &str, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        AppState::apply(cx, |state| {
            state.set_editing_action_ring_app(Some(app.into()))
        });
    });
    draw(cx);
}

/// Scrolls the library until `selector` can be clicked, then clicks it.
fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let editor = cx.debug_bounds("ring-slot-editor").expect("the editor");
    let target = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is offered"));
    cx.simulate_event(gpui::ScrollEvent {
        position: editor.center(),
        delta: gpui::ScrollDelta::Pixels(gpui::point(
            px(0.),
            editor.center().y - target.center().y,
        )),
        ..Default::default()
    });
    draw(cx);
    let target = cx.debug_bounds(selector).expect("still drawn");
    cx.simulate_click(target.center(), Modifiers::none());
    draw(cx);
}

fn slots(cx: &mut VisualTestContext) -> BTreeMap<ActionRingSlot, ActionRingEntry> {
    cx.update(|_, cx| {
        AppState::try_read(cx)
            .expect("state")
            .current_action_ring()
            .per_app
            .get(PHOTOSHOP)
            .expect("the Photoshop profile is saved")
            .slots
            .iter()
            .filter_map(|(slot, item)| Some((*slot, item.as_action()?.clone())))
            .collect()
    })
}

#[gpui::test]
fn functions_are_offered_in_a_photoshop_profile_only(cx: &mut TestAppContext) {
    let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
    let cx = open_panel(cx);
    assert!(cx.debug_bounds("ring-photoshop.new_layer").is_none());
    open_profile(r"c:\tools\other.exe", cx);
    assert!(cx.debug_bounds("ring-photoshop.new_layer").is_none());
    open_profile(PHOTOSHOP, cx);
    assert!(cx.debug_bounds("ring-photoshop.new_layer").is_some());
}

#[gpui::test]
fn picking_a_function_fills_the_slot_and_another_action_replaces_it(cx: &mut TestAppContext) {
    let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
    let cx = open_panel(cx);
    open_profile(PHOTOSHOP, cx);

    click("ring-photoshop.merge_down", cx);
    let saved = slots(cx);
    let top = &saved[&ActionRingSlot::Top];
    assert_eq!(
        photoshop::APP.function_of(top).map(|f| f.name_key),
        Some("photoshop.merge_down")
    );
    assert_eq!(top.custom_icon(), Some(ActionRingIcon::Merge));
    cx.update(|_, cx| {
        let ring = AppState::try_read(cx).expect("state").current_action_ring();
        assert_eq!(
            ring.default.entry(ActionRingSlot::Top).unwrap().action(),
            &Action::Cut,
            "the default ring is untouched"
        );
    });

    click("ring-action-Copy", cx);
    assert_eq!(
        slots(cx)[&ActionRingSlot::Top],
        ActionRingEntry::new(ring_action(Action::Copy))
    );
}

#[gpui::test]
fn the_starter_set_fills_a_new_profile_and_is_then_withdrawn(cx: &mut TestAppContext) {
    let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
    let cx = open_panel(cx);
    open_profile(PHOTOSHOP, cx);

    click("ring-photoshop-starter-set", cx);
    let saved = slots(cx);
    // The last one is a folder.
    assert_eq!(saved.len(), ActionRingSlot::ALL.len() - 1);
    assert_eq!(saved[&ActionRingSlot::Left].action(), &Action::Undo);
    assert_eq!(saved[&ActionRingSlot::Top], NEW_LAYER.entry());
    cx.update(|_, cx| {
        let ring = AppState::try_read(cx).expect("state").current_action_ring();
        let layout = &ring.per_app[&AppProfileKey::from(PHOTOSHOP)];
        let folder = layout.folder(ActionRingSlot::TopLeft).expect("a folder");
        assert_eq!(folder.slots.len(), ActionRingSlot::ALL.len());
        for entry in folder.slots.values() {
            assert!(entry.action().slider().is_some(), "{entry:?}");
        }
    });
    assert!(cx.debug_bounds("ring-photoshop-starter-set").is_none());
}

#[test]
fn a_profile_finds_its_own_application() {
    let apps = AppAliases::default();
    let id = |key: &str| AppFunctions::for_profile(&key.into(), &apps).map(|app| app.id);
    assert_eq!(id(PHOTOSHOP), Some("photoshop"));
    for key in [
        RESOLVE,
        "exe:resolve.exe",
        "com.blackmagic-design.DaVinciResolve",
    ] {
        assert_eq!(id(key), Some("resolve"), "{key}");
    }
    for key in [FIGMA, "exe:figma.exe", "com.figma.Desktop"] {
        assert_eq!(id(key), Some("figma"), "{key}");
    }
    for key in [
        r"c:\program files\adobe\adobe lightroom classic\lightroom.exe",
        r"d:\photo\lightroom.exe",
        "exe:lightroom.exe",
        "com.adobe.LightroomClassicCC7",
    ] {
        assert_eq!(id(key), Some("lightroom-classic"), "{key}");
    }
    for key in [
        r"D:\Adobe\Adobe Lightroom CC\lightroom.exe",
        "com.adobe.lightroomCC",
    ] {
        assert_eq!(id(key), Some("lightroom"), "{key}");
    }
    for key in [
        r"c:\users\me\appdata\local\figma\app-126.9.13\figma_agent.exe",
        r"c:\program files\blackmagic design\davinci resolve\fuscript.exe",
        "exe:resolver.exe",
        r"c:\program files\adobe\adobe lightroom classic\lightroomhelper.exe",
    ] {
        assert_eq!(id(key), None, "{key}");
    }
}

#[gpui::test]
fn a_resolve_profile_offers_resolve_functions(cx: &mut TestAppContext) {
    let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
    let cx = open_panel(cx);
    open_profile(RESOLVE, cx);
    assert!(cx.debug_bounds("ring-photoshop.new_layer").is_none());

    click("ring-resolve.add_outside_node", cx);
    cx.update(|_, cx| {
        let ring = AppState::try_read(cx).expect("state").current_action_ring();
        let layout = &ring.per_app[&AppProfileKey::from(RESOLVE)];
        let top = layout.entry(ActionRingSlot::Top).expect("an action");
        assert_eq!(
            resolve::APP.function_of(top).map(|f| f.name_key),
            Some("resolve.add_outside_node")
        );
    });
}

#[gpui::test]
fn the_figma_starter_set_brings_its_folders(cx: &mut TestAppContext) {
    let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
    let cx = open_panel(cx);
    open_profile(FIGMA, cx);

    click("ring-figma-starter-set", cx);
    cx.update(|_, cx| {
        let ring = AppState::try_read(cx).expect("state").current_action_ring();
        let layout = &ring.per_app[&AppProfileKey::from(FIGMA)];
        assert_eq!(layout.slots.len(), ActionRingSlot::ALL.len());
        let align = layout.folder(ActionRingSlot::Right).expect("a folder");
        assert_eq!(align.custom_label(), Some("Align"));
        assert_eq!(align.slots.len(), 7);
        assert!(
            align
                .slots
                .values()
                .all(|entry| figma::APP.function_of(entry).is_some())
        );
        assert!(layout.folder(ActionRingSlot::Bottom).is_some());
    });
}

#[gpui::test]
fn a_photoshop_profile_offers_every_slider(cx: &mut TestAppContext) {
    let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
    let offered: HashSet<_> = photoshop::APP
        .functions()
        .filter_map(|function| match function.command {
            Command::Adjust(adjustment) => Some(adjustment),
            _ => None,
        })
        .collect();
    assert_eq!(offered, PhotoshopAdjustment::ALL.iter().copied().collect());

    let cx = open_panel(cx);
    open_profile(PHOTOSHOP, cx);
    click("ring-adjustments.exposure", cx);
    let top = &slots(cx)[&ActionRingSlot::Top];
    assert_eq!(
        top,
        &ActionRingEntry::new(ring_action(Action::AdjustPhotoshop(
            PhotoshopAdjustment::Exposure
        ))),
        "its name follows the language"
    );
    assert_eq!(
        photoshop::APP.function_of(top).map(|f| f.name_key),
        Some("adjustments.exposure")
    );
}
