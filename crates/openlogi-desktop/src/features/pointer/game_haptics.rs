//! Vibration in games, on the Pointer tab of a mouse with a haptic motor.

use gpui::{App, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _};
use gpui_kit::component::button::{Button, ButtonGroup};
use gpui_kit::component::{Selectable as _, v_flex};
use openlogi_core::config::GameHaptics;

use crate::state::AppState;
use crate::ui::components::setting_text;
use crate::ui::theme::{Palette, SelectableStyle as _};

pub(crate) fn game_haptics_row(
    selected: GameHaptics,
    pal: Palette,
    cx: &App,
) -> impl IntoElement + use<> {
    v_flex()
        .gap_2()
        .child(setting_text(
            pal,
            tr!("pointer.game_haptics_sounds"),
            tr!("pointer.game_haptics_description"),
        ))
        .child(
            ButtonGroup::new("game-haptics")
                .w_full()
                .outline()
                .children(GameHaptics::ALL.map(|sounds| segment(sounds, selected, cx))),
        )
}

/// Each button commits its own choice: the group's own `on_click` hears only
/// pointer clicks, so Enter and Space on a focused segment would not reach it.
fn segment(sounds: GameHaptics, selected: GameHaptics, cx: &App) -> Button {
    let (id, label) = match sounds {
        GameHaptics::Off => ("game-haptics-off", tr!("common.off")),
        GameHaptics::LoudOnly => ("game-haptics-loud", tr!("pointer.game_haptics_loud_only")),
        GameHaptics::Balanced => (
            "game-haptics-balanced",
            tr!("pointer.game_haptics_balanced"),
        ),
        GameHaptics::Most => ("game-haptics-most", tr!("pointer.game_haptics_most")),
    };
    Button::new(id)
        .debug_selector(move || id.into())
        .flex_1()
        .label(label)
        .selected(selected == sounds)
        .selected_segment(selected == sounds, cx)
        .on_click(move |_, _, cx| {
            AppState::apply(cx, |state| state.commit_game_haptics(sounds));
        })
}

#[cfg(test)]
mod tests {
    use gpui::{
        Context, Modifiers, Render, TestAppContext, VisualTestContext, Window, div, px, size,
    };
    use openlogi_core::config::Config;

    use super::*;
    use crate::services::i18n::LOCALE_LOCK;
    use crate::state::tests::{force_sensing::mouse_state, install};
    use crate::ui::theme;

    struct Host;

    impl Render for Host {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .w(px(480.))
                .child(game_haptics_row(chosen(cx), theme::palette(cx), cx))
        }
    }

    fn chosen(cx: &App) -> GameHaptics {
        AppState::try_read(cx)
            .expect("state is installed")
            .current_game_haptics()
    }

    fn click(id: &'static str, cx: &mut VisualTestContext) {
        let bounds = cx.debug_bounds(id).expect("the choice renders");
        assert!(
            bounds.right() <= px(480.),
            "{id} {bounds:?} leaves the card"
        );
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// Greek has the longest labels.
    #[gpui::test]
    fn each_choice_is_saved_for_the_selected_mouse(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("el");
        cx.update(gpui_kit::init);
        let (state, _commands) = mouse_state(true, Config::default());
        install(state, cx);
        let (_view, cx) = cx.add_window_view(|_, _| Host);
        cx.simulate_resize(size(px(800.), px(600.)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|_, cx| assert_eq!(chosen(cx), GameHaptics::Off));
        for (id, sounds) in [
            ("game-haptics-most", GameHaptics::Most),
            ("game-haptics-loud", GameHaptics::LoudOnly),
            ("game-haptics-balanced", GameHaptics::Balanced),
            ("game-haptics-off", GameHaptics::Off),
        ] {
            click(id, cx);
            cx.update(|_, cx| assert_eq!(chosen(cx), sounds));
        }
        rust_i18n::set_locale("en");
    }
}
