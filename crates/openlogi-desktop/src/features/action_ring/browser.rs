//! The functions and mouse controls of web browsers.
//!
//! One profile serves every browser of a family, by way of an application
//! alias. Firefox and the browsers built on it are a family of their own, as
//! they open a private window with another shortcut than Chromium's.

use openlogi_core::app::AppAliases;
use openlogi_core::binding::{
    Action, ActionRingEntry, ActionRingIcon, ActionRingItem, ActionRingSlot, ButtonId, RingAction,
};
use openlogi_core::config::AppControls;

use super::app_functions::{AppFunctions, Function, Group, folder, function};
use crate::features::mouse::thumbwheel::ThumbwheelPreset;

const CHROMIUM_WINDOWS: &[&str] = &[
    "exe:chrome.exe",
    "exe:msedge.exe",
    "exe:opera.exe",
    "exe:brave.exe",
    "exe:vivaldi.exe",
    // Yandex Browser.
    "exe:browser.exe",
    "exe:chromium.exe",
    "exe:thorium.exe",
    "exe:arc.exe",
];
const CHROMIUM_MACOS: &[&str] = &[
    "com.google.Chrome",
    "com.microsoft.edgemac",
    "com.operasoftware.Opera",
    "com.brave.Browser",
    "com.vivaldi.Vivaldi",
    "ru.yandex.desktop.yandex-browser",
    "org.chromium.Chromium",
];
const FIREFOX_WINDOWS: &[&str] = &[
    "exe:firefox.exe",
    "exe:zen.exe",
    "exe:librewolf.exe",
    "exe:waterfox.exe",
    "exe:floorp.exe",
];
const FIREFOX_MACOS: &[&str] = &["org.mozilla.firefox"];

pub(crate) const CHROMIUM: AppFunctions = AppFunctions {
    id: "browser",
    title_key: "browser.functions",
    description_key: "browser.functions_description",
    use_starter_set_key: "browser.use_starter_set",
    matches: |file, _| is_listed(file, CHROMIUM_WINDOWS, CHROMIUM_MACOS),
    groups: CHROMIUM_GROUPS,
    starter_set: || starter_set(NEW_INCOGNITO_WINDOW),
    mouse_controls,
    marker: AppControls::Browser,
    profile: if HAS_PROFILE {
        Some("app:browser")
    } else {
        None
    },
};

pub(crate) const FIREFOX: AppFunctions = AppFunctions {
    id: "firefox",
    matches: |file, _| is_listed(file, FIREFOX_WINDOWS, FIREFOX_MACOS),
    groups: FIREFOX_GROUPS,
    starter_set: || starter_set(NEW_PRIVATE_WINDOW),
    marker: AppControls::Firefox,
    profile: if HAS_PROFILE {
        Some("app:firefox")
    } else {
        None
    },
    ..CHROMIUM
};

const HAS_PROFILE: bool = cfg!(any(target_os = "windows", target_os = "macos"));

/// `file` is lower-cased and has no `exe:`.
fn is_listed(file: &str, windows: &[&str], macos: &[&str]) -> bool {
    windows
        .iter()
        .any(|selector| selector.strip_prefix("exe:") == Some(file))
        || macos.iter().any(|id| id.eq_ignore_ascii_case(file))
}

/// Defines the alias behind the profile of a browser family. Does nothing for
/// any other application.
pub(crate) fn define_alias(aliases: &mut AppAliases, marker: AppControls) {
    let (alias, name, windows, macos) = match marker {
        AppControls::Browser => (
            "browser",
            rust_i18n::t!("browser.profile").into_owned(),
            CHROMIUM_WINDOWS,
            CHROMIUM_MACOS,
        ),
        AppControls::Firefox => (
            "firefox",
            "Firefox".to_owned(),
            FIREFOX_WINDOWS,
            FIREFOX_MACOS,
        ),
        _ => return,
    };
    if let Err(error) = aliases.define(alias, name, macos, windows) {
        tracing::warn!(%error, alias, "could not name the browsers");
    }
}

const NEW_INCOGNITO_WINDOW: Function = function(
    "browser.new_incognito_window",
    "Cmd+Shift+N",
    ActionRingIcon::User,
);
const NEW_PRIVATE_WINDOW: Function = function(
    "browser.new_private_window",
    "Cmd+Shift+P",
    ActionRingIcon::User,
);
const NEW_WINDOW: Function = function("browser.new_window", "Cmd+N", ActionRingIcon::Plus);
const FULL_SCREEN: Function = function(
    "browser.full_screen",
    if cfg!(target_os = "macos") {
        "Ctrl+Cmd+F"
    } else {
        "F11"
    },
    ActionRingIcon::Expand,
);
/// The browser asks for the folder's name, and saves nothing before that.
const BOOKMARK_ALL_TABS: Function = function(
    "browser.bookmark_all_tabs",
    "Cmd+Shift+D",
    ActionRingIcon::Folder,
);

const BOOKMARK_PAGE: Function = function("browser.bookmark_page", "Cmd+D", ActionRingIcon::Star);
const ADDRESS_BAR: Function = function("browser.address_bar", "Cmd+L", ActionRingIcon::Globe);
const HISTORY: Function = function(
    "browser.history",
    if cfg!(target_os = "macos") {
        "Cmd+Y"
    } else {
        "Ctrl+H"
    },
    ActionRingIcon::Book,
);
const DOWNLOADS: Function = function(
    "browser.downloads",
    if cfg!(target_os = "macos") {
        "Cmd+Shift+J"
    } else {
        "Ctrl+J"
    },
    ActionRingIcon::ArrowDown,
);

const PAGES: Group = Group {
    title_key: "browser.pages",
    description_key: None,
    functions: &[
        BOOKMARK_PAGE,
        BOOKMARK_ALL_TABS,
        ADDRESS_BAR,
        HISTORY,
        DOWNLOADS,
    ],
};

const CHROMIUM_GROUPS: &[Group] = &[
    Group {
        title_key: "browser.windows",
        description_key: None,
        functions: &[NEW_INCOGNITO_WINDOW, NEW_WINDOW, FULL_SCREEN],
    },
    PAGES,
];

const FIREFOX_GROUPS: &[Group] = &[
    Group {
        title_key: "browser.windows",
        description_key: None,
        functions: &[NEW_PRIVATE_WINDOW, NEW_WINDOW, FULL_SCREEN],
    },
    PAGES,
];

/// Back and Forward lie to the left and right, as in the browser.
fn starter_set(private_window: Function) -> Vec<(ActionRingSlot, ActionRingItem)> {
    [
        (ActionRingSlot::Top, Action::NewTab),
        (ActionRingSlot::Right, Action::BrowserForward),
        (ActionRingSlot::Bottom, Action::CloseTab),
        (ActionRingSlot::BottomLeft, Action::ReopenTab),
        (ActionRingSlot::Left, Action::BrowserBack),
    ]
    .into_iter()
    .filter_map(|(slot, action)| {
        let action = RingAction::new(action).ok()?;
        Some((slot, ActionRingEntry::new(action).into()))
    })
    .chain(
        [
            (ActionRingSlot::TopRight, private_window),
            (ActionRingSlot::TopLeft, BOOKMARK_ALL_TABS),
        ]
        .map(|(slot, function)| (slot, function.entry().into())),
    )
    .chain([(
        ActionRingSlot::BottomRight,
        folder(
            "browser.more",
            ActionRingIcon::Grid,
            [
                (ActionRingSlot::Top, BOOKMARK_PAGE),
                (ActionRingSlot::Right, HISTORY),
                (ActionRingSlot::Bottom, DOWNLOADS),
                (ActionRingSlot::Left, ADDRESS_BAR),
            ],
        ),
    )])
    .collect()
}

/// The side buttons are set too, so that they go back and forward in a browser
/// whatever they do elsewhere.
fn mouse_controls() -> [(ButtonId, Action); 4] {
    let wheel = ThumbwheelPreset::TabStrip.pair();
    [
        (ButtonId::ThumbwheelScrollUp, wheel.forward),
        (ButtonId::ThumbwheelScrollDown, wheel.backward),
        (ButtonId::Back, Action::MouseBack),
        (ButtonId::Forward, Action::MouseForward),
    ]
}
