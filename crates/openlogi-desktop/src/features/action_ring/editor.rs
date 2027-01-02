//! Categorized action, shortcut, path, and icon editor for one ring slot, and the
//! editor of a slot that holds a folder.

use std::rc::Rc;

use gpui::{
    AppContext as _, Entity, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    StatefulInteractiveElement as _, Styled, div, prelude::FluentBuilder as _, px,
};
use gpui_kit::base::ScrollBounce;
use gpui_kit::component::{
    Icon, Selectable as _, WindowExt as _, button::Button, h_flex, input::InputState,
    scroll::ScrollableElement as _, v_flex,
};
use openlogi_core::binding::{
    Action, ActionRingEntry, ActionRingFolder, ActionRingIcon, ActionRingPosition, ActionRingSlot,
    KeyCombo, RingAction,
};

use super::action_icons::action_icon_path;
use super::app_functions::{self, AppFunctions};
use super::{entry_caption, folder_caption};
use crate::features::binding_editor::{
    ActionOffer, PickFn, WorkflowScope, action_rows_with, add_field_editor, application_editor,
    editor_section, sound_output_button, workflow_button,
};
use crate::features::keyboard::editors::{PowerUserKind, TextEditorKind};
use crate::state::AppState;
use crate::ui::components::{
    Confirmation, LIST_FADE_H, control_input, list_fade, save_cancel_footer,
};
use crate::ui::theme::{Palette, Typography as _};

type ValidationFn = Rc<dyn Fn(Option<PowerUserKind>, &mut gpui::App)>;

/// Retained inputs and callbacks for the slot's parameterized actions.
pub(super) struct PowerUserInputs {
    pub(super) type_text: Entity<InputState>,
    pub(super) applescript: Entity<InputState>,
    pub(super) shell_command: Entity<InputState>,
    pub(super) invalid: Option<PowerUserKind>,
    pub(super) on_validation: ValidationFn,
}

impl PowerUserInputs {
    fn on_invalid(&self, kind: PowerUserKind) -> Rc<dyn Fn(&mut gpui::App)> {
        let on_validation = self.on_validation.clone();
        Rc::new(move |cx| on_validation(Some(kind), cx))
    }

    fn on_pick(&self, position: ActionRingPosition) -> PickFn {
        let on_validation = self.on_validation.clone();
        Rc::new(move |action, _, cx| {
            on_validation(None, cx);
            commit_action(position, action, cx);
        })
    }
}

/// What the open profile adds to the library.
#[derive(Clone, Copy)]
pub(super) enum LibraryProfile {
    /// The default layout, which applies to every application.
    Default,
    /// A profile of an application without functions of its own.
    OtherApp,
    /// A profile of an application with functions, and whether it has a saved
    /// layout.
    WithFunctions {
        app: &'static AppFunctions,
        saved: bool,
    },
}

impl LibraryProfile {
    pub(super) fn open(cx: &gpui::App) -> Self {
        let Some(state) = AppState::try_read(cx) else {
            return Self::Default;
        };
        match state.editing_action_ring_app() {
            None => Self::Default,
            Some(key) => match AppFunctions::for_profile(key, state.app_aliases()) {
                Some(app) => Self::WithFunctions {
                    app,
                    saved: state.action_ring_layout_is_saved(),
                },
                None => Self::OtherApp,
            },
        }
    }

    fn section(
        self,
        position: ActionRingPosition,
        current: Option<&ActionRingEntry>,
        power_user: &PowerUserInputs,
        pal: Palette,
    ) -> Option<gpui::Div> {
        match self {
            Self::Default => Some(app_functions::profile_hint(pal)),
            Self::OtherApp => None,
            Self::WithFunctions { app, saved } => {
                let on_validation = power_user.on_validation.clone();
                let on_picked: Rc<dyn Fn(&mut gpui::App)> =
                    Rc::new(move |cx| on_validation(None, cx));
                // The starter set fills the ring, not the folder being edited.
                let starter_set_done = saved || position.folder.is_some();
                Some(app.function_sections(position, current, starter_set_done, &on_picked, pal))
            }
        }
    }
}

/// The position being edited and the action it holds.
#[derive(Clone, Copy)]
pub(super) struct SelectedSlot<'a> {
    pub(super) position: ActionRingPosition,
    pub(super) entry: Option<&'a ActionRingEntry>,
}

pub(super) fn action_library(
    selected: SelectedSlot<'_>,
    application_input: &Entity<InputState>,
    shortcut_input: &Entity<InputState>,
    power_user: &PowerUserInputs,
    profile: LibraryProfile,
    library_scroll: &ScrollHandle,
    pal: Palette,
) -> impl IntoElement {
    let SelectedSlot {
        position,
        entry: current,
    } = selected;
    let current_action = current.map(ActionRingEntry::action).cloned();
    let current_label = current.map_or_else(|| tr!("action_ring.empty_slot"), entry_caption);

    editor_card(pal)
        .child(editor_header(
            position.slot,
            current_label,
            Button::new("ring-clear-slot")
                .compact()
                .label(tr!("action_ring.clear_slot"))
                .on_click(move |_, _, cx| commit_slot(position, None, cx)),
            pal,
        ))
        .child(action_rows_scroller(
            v_flex()
                .p_1p5()
                .pb(px(LIST_FADE_H))
                // Folders do not nest.
                .when(position.folder.is_none(), |library| {
                    library.child(make_folder_section(position.slot, pal))
                })
                // These go above the icons, which fill more than one screen of the list.
                .children(
                    sound_output_button(
                        current_action.as_ref(),
                        &power_user.on_pick(position),
                        WorkflowScope::Ring,
                    )
                    .map(|button| div().px_2().py_1().child(button)),
                )
                .children(profile.section(position, current, power_user, pal))
                .when_some(current_action.as_ref(), |library, action| {
                    library.child(icon_editor(
                        position,
                        action_icon_path(action),
                        tr!("action_ring.use_action_icon"),
                        current.and_then(ActionRingEntry::custom_icon),
                        pal,
                    ))
                })
                .child(application_editor(
                    "ring",
                    application_input,
                    power_user.invalid == Some(PowerUserKind::OpenApplication),
                    power_user.on_invalid(PowerUserKind::OpenApplication),
                    &power_user.on_pick(position),
                    pal,
                ))
                .children(
                    [
                        (TextEditorKind::TypeText, &power_user.type_text),
                        (TextEditorKind::RunAppleScript, &power_user.applescript),
                        (TextEditorKind::RunShellCommand, &power_user.shell_command),
                    ]
                    .into_iter()
                    .filter(|(kind, _)| kind.power_user_kind().is_available())
                    .map(|(kind, input)| text_action_editor(position, kind, input, power_user, pal)),
                )
                .child(workflow_button(
                    current_action.as_ref(),
                    &power_user.on_pick(position),
                    WorkflowScope::Ring,
                ))
                .children(action_sections(position, current_action.as_ref(), pal)),
            library_scroll,
            pal,
        ))
        // Pinned below the scrolling library so the field and its Add button
        // are never cut off by the card's height cap.
        .child(
            div()
                .flex_none()
                .border_t_1()
                .border_color(pal.border)
                .px_1p5()
                .pb_2()
                .child(shortcut_editor(position, shortcut_input, power_user, pal)),
        )
}

fn editor_card(pal: Palette) -> gpui::Div {
    v_flex()
        .debug_selector(|| "ring-slot-editor".into())
        .flex_1()
        .min_w(px(280.0))
        .max_w(px(320.0))
        .h(px(420.0))
        .overflow_hidden()
        .rounded(pal.card_radius)
        .border_1()
        .border_color(pal.border)
        .bg(pal.panel)
}

fn editor_header(
    slot: ActionRingSlot,
    caption: gpui::SharedString,
    clear: Button,
    pal: Palette,
) -> impl IntoElement {
    v_flex()
        .flex_none()
        .gap_1()
        .border_b_1()
        .border_color(pal.border)
        .p_3()
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .child(div().text_subheading().child(slot_title(slot)))
                .child(clear),
        )
        .child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child(caption),
        )
}

fn make_folder_section(slot: ActionRingSlot, pal: Palette) -> impl IntoElement {
    v_flex()
        .gap_1()
        .px_2()
        .py_1()
        .child(
            Button::new("ring-make-folder")
                .debug_selector(|| "ring-make-folder".into())
                .w_full()
                .icon(Icon::empty().path(ActionRingIcon::Folder.asset_path()))
                .label(tr!("action_ring.make_folder"))
                .on_click(move |_, _, cx| {
                    AppState::apply(cx, |state| state.make_action_ring_folder(slot));
                }),
        )
        .child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("action_ring.make_folder_description")),
        )
}

/// What the editor shows for a slot that holds a folder. The action library is
/// left out, because picking an action there would delete the folder's contents.
pub(super) fn folder_editor(
    slot: ActionRingSlot,
    folder: &ActionRingFolder,
    on_open: impl Fn(&mut gpui::App) + 'static,
    scroll: &ScrollHandle,
    pal: Palette,
) -> impl IntoElement {
    let empty = folder.slots.is_empty();
    let name = folder.custom_label().unwrap_or_default().to_owned();
    editor_card(pal)
        .child(editor_header(
            slot,
            folder_caption(folder),
            Button::new("ring-remove-folder")
                .debug_selector(|| "ring-remove-folder".into())
                .compact()
                .label(tr!("action_ring.remove_folder"))
                .on_click(move |_, window, cx| {
                    if empty {
                        commit_slot(slot, None, cx);
                    } else {
                        confirm_folder_removal(slot, window, cx);
                    }
                }),
            pal,
        ))
        .child(action_rows_scroller(
            v_flex()
                .p_1p5()
                .pb(px(LIST_FADE_H))
                .gap_1()
                .child(
                    v_flex()
                        .gap_2()
                        .px_2()
                        .py_1()
                        .child(
                            Button::new("ring-open-folder")
                                .debug_selector(|| "ring-open-folder".into())
                                .w_full()
                                .label(tr!("action_ring.open_folder"))
                                .on_click(move |_, _, cx| on_open(cx)),
                        )
                        .child(
                            Button::new("ring-rename-folder")
                                .debug_selector(|| "ring-rename-folder".into())
                                .w_full()
                                .label(tr!("action_ring.rename_folder"))
                                .on_click(move |_, window, cx| {
                                    open_folder_name_dialog(slot, &name, window, cx);
                                }),
                        )
                        .child(div().text_caption().text_color(pal.text_muted).child(
                            tr!("action_ring.folder_contents", count => folder.slots.len()),
                        )),
                )
                .child(icon_editor(
                    slot.into(),
                    ActionRingIcon::Folder.asset_path(),
                    tr!("action_ring.use_folder_icon"),
                    folder.custom_icon(),
                    pal,
                )),
            scroll,
            pal,
        ))
}

fn confirm_folder_removal(slot: ActionRingSlot, window: &mut gpui::Window, cx: &mut gpui::App) {
    Confirmation::new(|| {
        (
            tr!("action_ring.remove_folder_question"),
            tr!("action_ring.remove_folder_description"),
            tr!("action_ring.remove_folder"),
        )
    })
    .danger()
    .open(window, cx, move |_, cx| commit_slot(slot, None, cx));
}

fn open_folder_name_dialog(
    slot: ActionRingSlot,
    name: &str,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) {
    let input = cx.new(|cx| {
        let mut input = InputState::new(window, cx).placeholder(tr!("action_ring.folder"));
        input.set_value(name.to_owned(), window, cx);
        input
    });
    window.open_dialog(cx, move |dialog, window, cx| {
        input.update(cx, |input, cx| input.focus(window, cx));
        dialog
            .w(px(420.))
            .title(tr!("action_ring.folder_name"))
            .child(control_input(&input))
            .footer(save_cancel_footer())
            .on_ok({
                let input = input.clone();
                move |_, _, cx| {
                    let name = input.read(cx).value().to_string();
                    AppState::apply(cx, |state| {
                        state.commit_action_ring_folder_name(slot, &name)
                    });
                    true
                }
            })
    });
}

fn slot_title(slot: ActionRingSlot) -> gpui::SharedString {
    match slot {
        ActionRingSlot::Top => tr!("action_ring.top_slot"),
        ActionRingSlot::TopRight => tr!("action_ring.top_right_slot"),
        ActionRingSlot::Right => tr!("action_ring.right_slot"),
        ActionRingSlot::BottomRight => tr!("action_ring.bottom_right_slot"),
        ActionRingSlot::Bottom => tr!("action_ring.bottom_slot"),
        ActionRingSlot::BottomLeft => tr!("action_ring.bottom_left_slot"),
        ActionRingSlot::Left => tr!("action_ring.left_slot"),
        ActionRingSlot::TopLeft => tr!("action_ring.top_left_slot"),
    }
}

fn action_rows_scroller(
    content: impl IntoElement,
    scroll: &ScrollHandle,
    pal: Palette,
) -> impl IntoElement {
    div()
        .relative()
        .flex_1()
        .min_h_0()
        // The tab page claims every scroll while it overflows, unless a scroll
        // area inside it claims the scroll too. A plain `overflow_y_scroll`
        // does not, so the list would never move.
        .child(ScrollBounce::new(
            "ring-action-library-scroll",
            scroll,
            div()
                .id("ring-action-library")
                .size_full()
                .track_scroll(scroll)
                .overflow_y_scroll()
                .child(content),
        ))
        // Fade the cut-off bottom edge into the card so a partly visible row
        // reads as more content below rather than a clipped control.
        .child(list_fade(pal))
        .vertical_scrollbar(scroll)
}

fn icon_editor(
    position: ActionRingPosition,
    default_path: &'static str,
    default_label: gpui::SharedString,
    current: Option<ActionRingIcon>,
    pal: Palette,
) -> impl IntoElement {
    let default = icon_button(
        "ring-default-icon",
        default_path,
        default_label,
        current.is_none(),
        pal,
    )
    .on_click(move |_, _, cx| commit_icon(position, None, cx));

    v_flex()
        .gap_1()
        .child(editor_section(tr!("action_ring.icon"), pal))
        .child(
            h_flex().flex_wrap().gap_1().child(default).children(
                ActionRingIcon::ALL
                    .iter()
                    .copied()
                    .enumerate()
                    .map(move |(index, icon)| {
                        icon_button(
                            ("ring-custom-icon", index),
                            icon.asset_path(),
                            rust_i18n::t!(icon.translation_key()),
                            current == Some(icon),
                            pal,
                        )
                        .on_click(move |_, _, cx| commit_icon(position, Some(icon), cx))
                    }),
            ),
        )
}

fn icon_button(
    id: impl Into<gpui::ElementId>,
    path: &'static str,
    label: impl Into<gpui::SharedString>,
    selected: bool,
    pal: Palette,
) -> Button {
    Button::new(id)
        .size(px(32.0))
        .rounded(px(16.0))
        .selected(selected)
        .icon(Icon::empty().path(path).text_color(pal.text_muted))
        .tooltip(label)
}

fn shortcut_editor(
    position: ActionRingPosition,
    input: &Entity<InputState>,
    inputs: &PowerUserInputs,
    pal: Palette,
) -> impl IntoElement {
    let on_pick = inputs.on_pick(position);
    let on_invalid = inputs.on_invalid(PowerUserKind::CustomShortcut);
    div()
        .debug_selector(|| "ring-custom-shortcut".into())
        .child(add_field_editor(
            "ring",
            "shortcut",
            tr!("action_ring.custom_shortcut"),
            input,
            inputs.invalid == Some(PowerUserKind::CustomShortcut),
            move |text, window, cx| match text.parse::<KeyCombo>() {
                Ok(combo) => on_pick(Action::CustomShortcut(combo), window, cx),
                Err(_) => on_invalid(cx),
            },
            pal,
        ))
}

fn text_action_editor(
    position: ActionRingPosition,
    kind: TextEditorKind,
    input: &Entity<InputState>,
    inputs: &PowerUserInputs,
    pal: Palette,
) -> impl IntoElement {
    let on_pick = inputs.on_pick(position);
    let on_invalid = inputs.on_invalid(kind.power_user_kind());
    let field = match kind {
        TextEditorKind::TypeText => "text",
        TextEditorKind::RunAppleScript => "applescript",
        TextEditorKind::RunShellCommand => "command",
    };
    add_field_editor(
        "ring",
        field,
        tr!(kind.power_user_kind().heading_key()),
        input,
        inputs.invalid == Some(kind.power_user_kind()),
        move |text, window, cx| match kind.parse(text) {
            Some(action) => on_pick(action, window, cx),
            None => on_invalid(cx),
        },
        pal,
    )
}

fn action_sections(
    position: ActionRingPosition,
    current: Option<&Action>,
    pal: Palette,
) -> Vec<gpui::Div> {
    let hidden = Action::catalog()
        .into_iter()
        .filter(|action| RingAction::new(action.clone()).is_err())
        .collect::<Vec<_>>();
    let on_pick: PickFn = Rc::new(move |action, _, cx| commit_action(position, action, cx));
    action_rows_with(
        "ring-action",
        current,
        "",
        ActionOffer {
            hidden: &hidden,
            icon: Some(action_icon_path),
            ..ActionOffer::default()
        },
        &on_pick,
        pal,
    )
}

fn commit_action(position: ActionRingPosition, action: Action, cx: &mut gpui::App) {
    let Ok(action) = RingAction::new(action) else {
        return;
    };
    let current = AppState::try_read(cx)
        .and_then(|state| state.current_action_ring_layout().entry(position).cloned());
    match current {
        Some(current) => {
            let entry = app_functions::replacement(&current, action);
            AppState::apply(cx, |state| {
                state.commit_action_ring_entries([(position, entry)])
            });
        }
        None => commit_slot(position, Some(action), cx),
    }
}

fn commit_slot(
    position: impl Into<ActionRingPosition>,
    action: Option<RingAction>,
    cx: &mut gpui::App,
) {
    AppState::apply(cx, |state| state.commit_action_ring_slot(position, action));
}

fn commit_icon(position: ActionRingPosition, icon: Option<ActionRingIcon>, cx: &mut gpui::App) {
    AppState::apply(cx, |state| state.commit_action_ring_icon(position, icon));
}

#[cfg(test)]
mod tests {
    use crate::ui::theme;

    use gpui::{
        Context, Render, ScrollDelta, ScrollEvent, ScrollHandle, TestAppContext, Window, point, px,
    };

    use super::*;

    /// Edits a slot that holds an action so the icon grid is shown too.
    struct SlotEditorView {
        application: Entity<InputState>,
        shortcut: Entity<InputState>,
        power_user: PowerUserInputs,
        library_scroll: ScrollHandle,
    }

    impl Render for SlotEditorView {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let cut = RingAction::new(Action::Cut).expect("Cut is a ring action");
            h_flex().w(px(640.0)).items_start().child(action_library(
                SelectedSlot {
                    position: ActionRingSlot::Top.into(),
                    entry: Some(&ActionRingEntry::new(cut)),
                },
                &self.application,
                &self.shortcut,
                &self.power_user,
                LibraryProfile::Default,
                &self.library_scroll,
                theme::palette(cx),
            ))
        }
    }

    struct NestedScrollView {
        page_scroll: ScrollHandle,
        sidebar_scroll: ScrollHandle,
    }

    impl Render for NestedScrollView {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div()
                .id("page-scroll")
                .w(px(160.0))
                .h(px(120.0))
                .track_scroll(&self.page_scroll)
                .overflow_y_scroll()
                .child(
                    v_flex()
                        .h(px(300.0))
                        .child(
                            v_flex()
                                .w(px(160.0))
                                .h(px(100.0))
                                .child(action_rows_scroller(
                                    div().h(px(240.0)),
                                    &self.sidebar_scroll,
                                    theme::palette(cx),
                                )),
                        )
                        .child(div().h(px(200.0))),
                )
        }
    }

    #[gpui::test]
    fn sidebar_scroll_does_not_move_the_page(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        cx.update(gpui_kit::init);
        let page_scroll = ScrollHandle::new();
        let sidebar_scroll = ScrollHandle::new();
        let (_, cx) = cx.add_window_view({
            let page_scroll = page_scroll.clone();
            let sidebar_scroll = sidebar_scroll.clone();
            move |_, _| NestedScrollView {
                page_scroll,
                sidebar_scroll,
            }
        });
        cx.run_until_parked();
        cx.update(|window, cx| drop(window.draw(cx)));

        let overlay_before = cx
            .debug_bounds("scrollbar-overlay")
            .expect("scrollbar overlay should exist");
        assert_eq!(overlay_before.origin, point(px(0.0), px(0.0)));
        assert_eq!(overlay_before.size, gpui::size(px(160.0), px(100.0)));

        cx.simulate_event(ScrollEvent {
            position: point(px(80.0), px(50.0)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-20.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        cx.update(|window, cx| drop(window.draw(cx)));

        assert_eq!(sidebar_scroll.offset().y, px(-20.0));
        assert_eq!(page_scroll.offset().y, px(0.0));

        let overlay_after_sidebar_scroll = cx
            .debug_bounds("scrollbar-overlay")
            .expect("scrollbar overlay should exist");
        assert_eq!(overlay_after_sidebar_scroll.origin, point(px(0.0), px(0.0)));
        assert_eq!(
            overlay_after_sidebar_scroll.size,
            gpui::size(px(160.0), px(100.0))
        );

        // Near the bottom of the scrollbar track.
        cx.simulate_click(point(px(155.0), px(80.0)), gpui::Modifiers::default());
        cx.run_until_parked();
        cx.update(|window, cx| drop(window.draw(cx)));

        assert!(sidebar_scroll.offset().y < px(-20.0));
        assert_eq!(page_scroll.offset().y, px(0.0));

        // Outside the sidebar, so the outer page scrolls.
        cx.simulate_event(ScrollEvent {
            position: point(px(10.0), px(110.0)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-15.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        cx.update(|window, cx| drop(window.draw(cx)));

        assert_eq!(page_scroll.offset().y, px(-15.0));

        let overlay_after_page_scroll = cx
            .debug_bounds("scrollbar-overlay")
            .expect("scrollbar overlay should exist");
        assert_eq!(overlay_after_page_scroll.origin, point(px(0.0), px(-15.0)));
    }

    /// The page scrolls the way a detail tab does.
    struct TabPageView {
        list_scroll: ScrollHandle,
    }

    impl Render for TabPageView {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(160.0)).h(px(120.0)).child(
                v_flex()
                    .size_full()
                    .overflow_y_scrollbar()
                    .child(
                        v_flex()
                            .debug_selector(|| "tab-page-list".into())
                            .flex_none()
                            .w(px(160.0))
                            .h(px(100.0))
                            .child(action_rows_scroller(
                                div().h(px(240.0)),
                                &self.list_scroll,
                                theme::palette(cx),
                            )),
                    )
                    .child(div().flex_none().h(px(200.0))),
            )
        }
    }

    #[gpui::test]
    fn the_list_scrolls_while_the_tab_page_overflows(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        cx.update(gpui_kit::init);
        let list_scroll = ScrollHandle::new();
        let (_, cx) = cx.add_window_view({
            let list_scroll = list_scroll.clone();
            move |_, _| TabPageView { list_scroll }
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let before = cx.debug_bounds("tab-page-list").expect("the list renders");

        cx.simulate_event(ScrollEvent {
            position: point(px(80.0), px(50.0)),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-20.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));

        assert_eq!(list_scroll.offset().y, px(-20.0), "the list scrolls");
        assert_eq!(
            cx.debug_bounds("tab-page-list"),
            Some(before),
            "the page stays put"
        );
    }

    #[gpui::test]
    fn custom_shortcut_stays_inside_the_slot_editor(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        cx.update(gpui_kit::init);
        let library_scroll = ScrollHandle::new();
        let (_, cx) = cx.add_window_view({
            let library_scroll = library_scroll.clone();
            move |window, cx| {
                let mut input = || cx.new(|cx| InputState::new(window, cx));
                SlotEditorView {
                    application: input(),
                    shortcut: input(),
                    power_user: PowerUserInputs {
                        type_text: input(),
                        applescript: input(),
                        shell_command: input(),
                        invalid: None,
                        on_validation: Rc::new(|_, _| {}),
                    },
                    library_scroll,
                }
            }
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        assert!(cx.debug_bounds("ring-action-MissionControl").is_some());
        assert!(cx.debug_bounds("ring-action-None").is_none());
        assert!(cx.debug_bounds("ring-action-ShowActionsRing").is_none());

        let card = cx
            .debug_bounds("ring-slot-editor")
            .expect("the slot editor renders");
        let shortcut = cx
            .debug_bounds("ring-custom-shortcut")
            .expect("the custom shortcut editor renders");
        assert!(
            shortcut.top() >= card.top() && shortcut.bottom() <= card.bottom(),
            "custom shortcut {shortcut:?} is cut off by the slot editor {card:?}"
        );

        cx.simulate_event(ScrollEvent {
            position: card.center(),
            delta: ScrollDelta::Pixels(point(px(0.0), px(-200.0))),
            ..Default::default()
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert!(library_scroll.offset().y < px(0.0), "the library scrolls");
        assert_eq!(cx.debug_bounds("ring-custom-shortcut"), Some(shortcut));
    }

    #[test]
    fn power_user_action_builds_the_matching_variant() {
        assert_eq!(
            TextEditorKind::TypeText.parse("hello".to_string()),
            Some(Action::TypeText("hello".to_string()))
        );
        assert_eq!(
            TextEditorKind::RunAppleScript.parse("beep".to_string()),
            Some(Action::RunAppleScript("beep".to_string()))
        );
        assert_eq!(
            TextEditorKind::RunShellCommand.parse("echo hi".to_string()),
            Some(Action::RunShellCommand("echo hi".to_string()))
        );
    }

    #[test]
    fn text_action_rejects_empty_text_and_blank_commands() {
        assert_eq!(
            TextEditorKind::RunShellCommand.parse(" \t ".to_string()),
            None
        );
        assert_eq!(TextEditorKind::TypeText.parse(String::new()), None);
        assert_eq!(
            TextEditorKind::TypeText.parse("  ".to_string()),
            Some(Action::TypeText("  ".to_string()))
        );
    }
}
