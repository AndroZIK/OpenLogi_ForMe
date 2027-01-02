use openlogi_core::config::GameHaptics;

use super::*;
use crate::orchestrator::GameHapticsTarget;

const GAME: &str = r"d:\steam\steamapps\common\counter-strike\game\bin\win64\cs2.exe";

fn haptic_mouse(key: &str, slot: u8, online: bool) -> AgentDevice {
    AgentDevice {
        capabilities: Some(Capabilities {
            haptic_feedback: true,
            ..Capabilities::default()
        }),
        ..dev(key, slot, online)
    }
}

fn config(sounds: GameHaptics) -> Config {
    let mut config = Config::default();
    config.edit_device(&ConfigKey::legacy_model("mouse"), |device| {
        device.game_haptics = sounds;
    });
    config
}

fn target(orch: &Orchestrator) -> Option<GameHapticsTarget> {
    orch.shared().game_haptics.borrow().as_ref().clone()
}

fn front(orch: &mut Orchestrator, app: &str) {
    orch.set_current_app(Some(ForegroundApp::unnamed(app.into())));
}

#[test]
fn the_mouse_vibrates_only_while_a_game_is_in_front() {
    let mut orch = orchestrator(config(GameHaptics::Balanced));
    // The selected device is a keyboard; the mouse is used all the same.
    orch.devices = vec![dev("keyboard", 1, true), haptic_mouse("mouse", 2, true)];
    front(&mut orch, r"c:\windows\explorer.exe");
    assert_eq!(target(&orch), None);

    front(&mut orch, GAME);
    assert_eq!(
        target(&orch),
        Some(GameHapticsTarget {
            app: GAME.into(),
            route: orch.devices[1].route.clone().expect("a route"),
            sensitivity: GameHaptics::Balanced,
        })
    );

    orch.set_current_app(None);
    assert_eq!(target(&orch), None);
}

#[test]
fn a_mouse_that_is_off_away_or_without_a_motor_stays_still() {
    for (sounds, mouse) in [
        (GameHaptics::Off, haptic_mouse("mouse", 2, true)),
        (GameHaptics::Most, haptic_mouse("mouse", 2, false)),
        (GameHaptics::Most, dev("mouse", 2, true)),
    ] {
        let mut orch = orchestrator(config(sounds));
        orch.devices = vec![mouse];
        front(&mut orch, GAME);
        assert_eq!(target(&orch), None);
    }
}

#[test]
fn a_saved_change_applies_while_the_game_is_running() {
    let mut orch = orchestrator(config(GameHaptics::Off));
    orch.devices = vec![haptic_mouse("mouse", 2, true)];
    front(&mut orch, GAME);
    assert_eq!(target(&orch), None);
    orch.reload_config(config(GameHaptics::LoudOnly));
    assert_eq!(
        target(&orch).map(|target| target.sensitivity),
        Some(GameHaptics::LoudOnly)
    );
    orch.reload_config(config(GameHaptics::Off));
    assert_eq!(target(&orch), None);
}
