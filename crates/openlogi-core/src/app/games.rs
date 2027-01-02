//! Which applications are games.
//!
//! Game stores install every game below a directory of their own, so the path
//! of the executable in front is enough: nothing asks a store, reads its files,
//! or touches the game.

use std::path::Path;

use super::AppProfileKey;

/// No application is identified by it, for the reasons given for `app:` keys.
const GAMES_PROFILE: &str = "category:games";

/// Directories whose subdirectories each hold one game.
const LIBRARIES: [&[&str]; 10] = [
    &["steamapps", "common"],
    &["xboxgames"],
    &["epic games"],
    &["gog galaxy", "games"],
    &["gog games"],
    &["ea games"],
    &["origin games"],
    &["ubisoft game launcher", "games"],
    &["riot games"],
    &["rockstar games"],
];

/// What stores keep beside the games: their own programs, and applications
/// Steam sells.
const NOT_GAMES: [&str; 14] = [
    "aseprite",
    "blender",
    "godot engine",
    "krita",
    "launcher",
    "lossless scaling",
    "obs studio",
    "riot client",
    "social club",
    "soundpad",
    "steam",
    "steamvr",
    "steamworks shared",
    "wallpaper_engine",
];

/// Store clients, which people also install in a `Games` directory.
const STORE_CLIENTS: [&str; 10] = [
    "battle.net.exe",
    "eadesktop.exe",
    "ealauncher.exe",
    "epicgameslauncher.exe",
    "galaxyclient.exe",
    "launcher.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "ubisoftconnect.exe",
    "upc.exe",
];

impl AppProfileKey {
    /// The profile of every game that has no profile of its own.
    #[must_use]
    pub fn games() -> Self {
        Self::new(GAMES_PROFILE)
    }

    /// Whether this is [`Self::games`].
    #[must_use]
    pub fn is_games(&self) -> bool {
        self.as_str() == GAMES_PROFILE
    }
}

/// Whether `app` is the path of a Windows executable that a store installed as
/// a game, or that is in a `Games` directory at the root of a drive.
pub(super) fn is_game(app: &str) -> bool {
    let path = app.to_lowercase();
    let mut parts: Vec<&str> = path.split(['\\', '/']).collect();
    let Some(file) = parts.pop() else {
        return false;
    };
    let is_executable = Path::new(file)
        .extension()
        .is_some_and(|extension| extension == "exe");
    if !is_executable || STORE_CLIENTS.contains(&file) {
        return false;
    }
    let in_library = LIBRARIES.iter().find_map(|library| {
        let start = parts
            .windows(library.len())
            .position(|directories| directories == *library)?;
        parts.get(start + library.len())
    });
    let game = in_library.or_else(|| match parts.as_slice() {
        [drive, "games" | "игры", game, ..] if drive.ends_with(':') => Some(game),
        _ => None,
    });
    // Unreal Engine is installed beside the games as `UE_5.6`.
    game.is_some_and(|game| !NOT_GAMES.contains(game) && !game.starts_with("ue_"))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::super::{AppAliases, AppContext, AppId, overlay_for, profile_key_for};
    use super::*;

    const COUNTER_STRIKE: &str =
        r"d:\steamlibrary\steamapps\common\counter-strike global offensive\game\bin\win64\cs2.exe";

    #[test]
    fn executables_in_game_libraries_are_games() {
        for path in [
            COUNTER_STRIKE,
            r"C:\Program Files (x86)\Steam\steamapps\common\Hades II\Ship\Hades2.exe",
            r"c:\xboxgames\forza horizon 5\content\forzahorizon5.exe",
            r"c:\program files\epic games\fortnite\fortnitegame\binaries\win64\fortniteclient-win64-shipping.exe",
            r"c:\program files (x86)\gog galaxy\games\cyberpunk 2077\bin\x64\cyberpunk2077.exe",
            r"c:\gog games\gothic\system\gothic.exe",
            r"c:\program files\ea games\apex\r5apex.exe",
            r"c:\program files (x86)\ubisoft\ubisoft game launcher\games\anno 1800\bin\win64\anno1800.exe",
            r"c:\riot games\valorant\live\shootergame\binaries\win64\valorant-win64-shipping.exe",
            r"d:\games\stalker\bin\xr_3da.exe",
            r"d:\игры\готика\system\gothic.exe",
            r"d:\games\steam\steamapps\common\hades\x64\hades.exe",
        ] {
            assert!(is_game(path), "{path}");
        }
    }

    #[test]
    fn stores_tools_and_ordinary_applications_are_not_games() {
        for path in [
            r"c:\program files (x86)\steam\steam.exe",
            r"c:\program files (x86)\steam\bin\cef\cef.win7x64\steamwebhelper.exe",
            r"d:\games\steam\steam.exe",
            r"d:\games\steam\steamapps\common\wallpaper_engine\wallpaper64.exe",
            r"c:\steam\steamapps\common\blender\blender.exe",
            r"c:\program files\epic games\ue_5.6\engine\binaries\win64\unrealeditor.exe",
            r"c:\program files (x86)\epic games\launcher\portal\binaries\win64\epicgameslauncher.exe",
            r"c:\riot games\riot client\riotclientservices.exe",
            r"c:\program files\rockstar games\launcher\launcher.exe",
            r"c:\program files\adobe\adobe photoshop 2026\photoshop.exe",
            r"c:\users\me\documents\games\notes\editor.exe",
            r"d:\games\setup.exe",
            r"d:\steamapps\common\stray.exe",
            r"d:\steamapps\common\game\readme.txt",
            "steam_app_730",
            "com.example.games",
            "",
        ] {
            assert!(!is_game(path), "{path}");
        }
    }

    #[test]
    fn the_games_profile_applies_only_where_no_other_profile_does() {
        let game = AppId::from(COUNTER_STRIKE);
        let aliases = AppAliases::default();
        let mut profiles = BTreeMap::from([(AppProfileKey::games(), "games")]);
        let resolved = |profiles: &BTreeMap<AppProfileKey, &'static str>, app: &AppId| {
            overlay_for(profiles, &aliases, AppContext::Foreground(app)).copied()
        };
        assert_eq!(resolved(&profiles, &game), Some("games"));
        assert_eq!(
            profile_key_for(&profiles, &aliases, &game),
            Some(&AppProfileKey::games())
        );
        assert_eq!(
            resolved(&profiles, &r"c:\windows\explorer.exe".into()),
            None
        );

        profiles.insert("exe:cs2.exe".into(), "own");
        assert_eq!(resolved(&profiles, &game), Some("own"));
    }

    /// A new profile of one game starts from the default bindings, as the
    /// profile of any other application does.
    #[test]
    fn an_editor_shows_the_games_profile_only_under_its_own_key() {
        let profiles = BTreeMap::from([(AppProfileKey::games(), "games")]);
        let aliases = AppAliases::default();
        let shown =
            |key: &AppProfileKey| overlay_for(&profiles, &aliases, AppContext::Profile(key));
        assert_eq!(shown(&AppProfileKey::games()), Some(&"games"));
        assert_eq!(shown(&COUNTER_STRIKE.into()), None);
    }
}
