//! The dialog that picks the sound output devices an action switches between.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, InteractiveElement as _, IntoElement, ParentElement, Render,
    Role, StatefulInteractiveElement as _, Styled, Task, Window, div, prelude::FluentBuilder as _,
    rems,
};
use gpui_kit::component::{
    Disableable as _, Icon, Selectable as _, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use openlogi_audio::AudioError;
use openlogi_core::binding::{Action, ActionRingIcon, AudioOutput, AudioOutputs};
use tracing::warn;

use super::{PickFn, WorkflowScope, editor_scroll_list};
use crate::ui::components::{MenuRow, control_button};
use crate::ui::theme::{self, Typography as _};

/// What the system answered when it was asked for its devices.
enum Connected {
    Loading,
    Known(Vec<AudioOutput>),
}

/// Owns the choice until the caller commits or discards it.
struct SoundOutputEditor {
    connected: Connected,
    /// The devices the action had when the dialog opened. They stay listed
    /// while they are unplugged, so that they can be seen and removed.
    bound: Vec<AudioOutput>,
    /// In the order they take turns.
    chosen: Vec<AudioOutput>,
    on_pick: PickFn,
    _load: Task<()>,
}

impl SoundOutputEditor {
    fn new(current: Option<&Action>, on_pick: PickFn, cx: &mut Context<Self>) -> Self {
        let bound = match current {
            Some(Action::SwitchAudioOutput(outputs)) => outputs.as_slice().to_vec(),
            _ => Vec::new(),
        };
        let load = cx.background_spawn(async { openlogi_audio::outputs() });
        Self {
            connected: Connected::Loading,
            chosen: bound.clone(),
            bound,
            on_pick,
            _load: cx.spawn(async move |editor, cx| {
                let outputs = load.await;
                // The dialog may have been closed meanwhile.
                let _ = editor.update(cx, |editor, cx| editor.show(outputs, cx));
            }),
        }
    }

    fn show(&mut self, outputs: Result<Vec<AudioOutput>, AudioError>, cx: &mut Context<Self>) {
        self.connected = Connected::Known(outputs.unwrap_or_else(|error| {
            warn!(%error, "could not list the sound outputs");
            Vec::new()
        }));
        cx.notify();
    }

    /// Each listed device, and whether it is connected.
    fn rows(&self) -> Vec<(AudioOutput, bool)> {
        let Connected::Known(connected) = &self.connected else {
            return Vec::new();
        };
        let absent = self
            .bound
            .iter()
            .filter(|bound| connected.iter().all(|output| output.id != bound.id));
        connected
            .iter()
            .map(|output| (output.clone(), true))
            .chain(absent.map(|output| (output.clone(), false)))
            .collect()
    }

    fn toggle(&mut self, output: &AudioOutput, cx: &mut Context<Self>) {
        if self.chosen.iter().any(|chosen| chosen.id == output.id) {
            self.chosen.retain(|chosen| chosen.id != output.id);
        } else {
            self.chosen.push(output.clone());
        }
        cx.notify();
    }

    fn save(&self, window: &mut Window, cx: &mut App) {
        if let Ok(outputs) = AudioOutputs::new(self.chosen.clone()) {
            (self.on_pick)(Action::SwitchAudioOutput(outputs), window, cx);
        }
    }

    fn row(
        &self,
        index: usize,
        output: AudioOutput,
        connected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let pal = theme::palette(cx);
        let selected = self.chosen.iter().any(|chosen| chosen.id == output.id);
        let name = output.name.clone();
        MenuRow::choice(
            ("sound-output", index),
            Icon::empty()
                .path(ActionRingIcon::Volume.asset_path())
                .text_color(pal.text_muted),
            v_flex()
                .min_w_0()
                .child(div().truncate().child(name.clone()))
                .when(!connected, |label| {
                    label.child(
                        div()
                            .text_caption()
                            .text_color(pal.text_muted)
                            .child(tr!("actions.sound_output_not_connected")),
                    )
                }),
        )
        .debug_selector(move || format!("sound-output-{index}"))
        .selected(selected)
        .role(Role::MenuItem)
        .aria_label(name)
        .on_click(cx.listener(move |editor, _, _, cx| editor.toggle(&output, cx)))
    }
}

impl Render for SoundOutputEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx);
        let rows = self.rows();
        let status = match &self.connected {
            Connected::Loading => Some(tr!("actions.sound_output_loading")),
            Connected::Known(_) if rows.is_empty() => Some(tr!("actions.sound_output_none")),
            Connected::Known(_) => None,
        };
        let rows: Vec<_> = rows
            .into_iter()
            .enumerate()
            .map(|(index, (output, connected))| self.row(index, output, connected, cx))
            .collect();
        v_flex()
            .debug_selector(|| "sound-output-editor".into())
            .tab_group()
            .gap_3()
            .min_w_0()
            .child(
                div()
                    .text_caption()
                    .text_color(pal.text_muted)
                    .child(tr!("actions.sound_output_description")),
            )
            .children(status.map(|status| {
                div()
                    .debug_selector(|| "sound-output-status".into())
                    .text_body()
                    .text_color(pal.text_muted)
                    .child(status)
            }))
            .child(editor_scroll_list("sound-output-list", rows))
            .child(
                h_flex()
                    .gap_2()
                    .justify_end()
                    .child(
                        Button::new("sound-output-cancel")
                            .ghost()
                            .label(tr!("common.cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("sound-output-save")
                            .debug_selector(|| "sound-output-save".into())
                            .primary()
                            .label(tr!("common.save"))
                            .disabled(self.chosen.is_empty())
                            .on_click(cx.listener(|editor, _, window, cx| editor.save(window, cx))),
                    ),
            )
    }
}

/// `None` where the sound output cannot be switched.
pub(crate) fn sound_output_button(
    current: Option<&Action>,
    on_pick: &PickFn,
    scope: WorkflowScope,
) -> Option<impl IntoElement + use<>> {
    openlogi_audio::SUPPORTED.then(|| button(current, on_pick, scope))
}

fn button(
    current: Option<&Action>,
    on_pick: &PickFn,
    scope: WorkflowScope,
) -> impl IntoElement + use<> {
    let current = current.cloned();
    let on_pick = on_pick.clone();
    control_button("edit-sound-output")
        .debug_selector(|| "edit-sound-output".into())
        .w_full()
        .icon(Icon::empty().path(ActionRingIcon::Headphones.asset_path()))
        .label(tr!("actions.sound_output"))
        .on_click(move |_, window, cx| {
            let target = scope.target(cx);
            let on_pick = on_pick.clone();
            let editor = cx.new(|cx| {
                SoundOutputEditor::new(
                    current.as_ref(),
                    Rc::new(move |action, window, cx| {
                        if scope.target(cx) == target {
                            on_pick(action, window, cx);
                        }
                        window.close_dialog(cx);
                    }),
                    cx,
                )
            });
            window.open_dialog(cx, move |dialog, window, _| {
                let submit = editor.clone();
                dialog
                    .w(rems(28.).to_pixels(window.rem_size()))
                    .title(tr!("actions.sound_output_heading"))
                    .child(editor.clone())
                    .on_ok(move |_, window, cx| {
                        submit.update(cx, |editor, cx| editor.save(window, cx));
                        false
                    })
            });
        })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, px, size};

    type Saved = Rc<RefCell<Option<Action>>>;

    fn output(id: &str) -> AudioOutput {
        AudioOutput {
            id: id.into(),
            name: format!("Device {id}"),
        }
    }

    fn switch(ids: &[&str]) -> Action {
        let outputs = ids.iter().map(|id| output(id)).collect();
        Action::SwitchAudioOutput(AudioOutputs::new(outputs).expect("a device is named"))
    }

    fn open<'a>(
        current: Option<&Action>,
        connected: &[&str],
        cx: &'a mut TestAppContext,
    ) -> (Entity<SoundOutputEditor>, Saved, &'a mut VisualTestContext) {
        cx.update(gpui_kit::init);
        let saved = Saved::default();
        let result = saved.clone();
        let (editor, cx) = cx.add_window_view(|_, cx| {
            SoundOutputEditor::new(
                current,
                Rc::new(move |action, _, _| *result.borrow_mut() = Some(action)),
                cx,
            )
        });
        cx.simulate_resize(size(px(640.), px(700.)));
        // The system's own answer comes first, then the one under test.
        cx.run_until_parked();
        let connected = connected.iter().map(|id| output(id)).collect();
        editor.update(cx, |editor, cx| editor.show(Ok(connected), cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        (editor, saved, cx)
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let bounds = cx.debug_bounds(selector).expect(selector);
        cx.simulate_click(bounds.center(), Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    #[gpui::test]
    fn devices_are_saved_in_the_order_they_were_chosen(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        let (_, saved, cx) = open(None, &["a", "b", "c"], cx);
        click(cx, "sound-output-save");
        assert_eq!(*saved.borrow(), None, "nothing is chosen yet");
        click(cx, "sound-output-2");
        click(cx, "sound-output-1");
        click(cx, "sound-output-0");
        click(cx, "sound-output-1");
        click(cx, "sound-output-save");
        assert_eq!(*saved.borrow(), Some(switch(&["c", "a"])));
    }

    #[gpui::test]
    fn a_bound_device_that_is_unplugged_stays_listed(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        let bound = switch(&["gone", "a"]);
        let (editor, saved, cx) = open(Some(&bound), &["a", "b"], cx);
        let rows = editor.read_with(cx, |editor, _| editor.rows());
        assert_eq!(
            rows,
            [
                (output("a"), true),
                (output("b"), true),
                (output("gone"), false)
            ]
        );
        click(cx, "sound-output-save");
        assert_eq!(*saved.borrow(), Some(bound));
        click(cx, "sound-output-2");
        click(cx, "sound-output-save");
        assert_eq!(*saved.borrow(), Some(switch(&["a"])));
    }

    #[gpui::test]
    fn a_computer_without_devices_says_so(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        let (editor, _, cx) = open(None, &["a"], cx);
        assert!(cx.debug_bounds("sound-output-status").is_none());
        editor.update(cx, |editor, cx| {
            editor.show(Err(AudioError::Unsupported), cx);
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(cx.debug_bounds("sound-output-status").is_some());
    }
}
