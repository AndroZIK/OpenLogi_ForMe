use crate::ui::theme::FocusRingStyle as _;
use std::sync::Arc;

use gpui::{
    Anchor, Context, Entity, InteractiveElement, IntoElement, ParentElement, Role,
    StatefulInteractiveElement as _, Styled, UniformListScrollHandle, WeakEntity, div,
    prelude::FluentBuilder as _, px, uniform_list,
};
use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::{
    Icon, IconName, h_flex,
    popover::{Popover, PopoverState},
    scroll::ScrollableElement as _,
    v_flex,
};

use super::browse::{self, BrowseError};
use super::catalog::{AppCatalogPicker, ApplicationIconState, ProfileIconCache};
use super::shell::application_mark;
use super::{
    AddAppChoices, CatalogPresentation, ProfileChoice, ProfileScopeActions, ProfileScopeModel,
};
use crate::features::binding_editor::{compact_panel, divider, title};
use crate::ui::components::{MenuRow, control_button, control_input};
use crate::ui::theme::{Palette, PressableStyle as _, SelectableStyle as _, Typography as _};

const APP_ROW_H: f32 = 44.;
/// The height of the two-line text block, so the 64 px source rendition maps
/// 1:1 at 2× scale.
const ROW_ICON_EDGE: f32 = 32.;

pub(super) fn add_app_popover(
    id_base: &'static str,
    model: ProfileScopeModel,
    catalog: Entity<AppCatalogPicker>,
    icons: ProfileIconCache,
    actions: ProfileScopeActions,
    pal: Palette,
) -> impl IntoElement {
    let catalog_on_open = catalog.clone();
    Popover::new(format!("{id_base}:add-app-popover"))
        .anchor(Anchor::TopRight)
        // `compact_panel` is the surface; the popover chrome would wrap it in
        // a second padded, differently-rounded box.
        .appearance(false)
        .trigger(
            control_button(format!("{id_base}:add-app-profile"))
                .debug_selector(move || format!("{id_base}:add-app-profile"))
                .outline()
                .icon(IconName::Plus)
                .label(tr!("profiles.add_app")),
        )
        .on_open_change(move |open, window, cx| {
            if *open {
                catalog_on_open.update(cx, |catalog, cx| catalog.reset(window, cx));
            }
        })
        .content(move |_state, window, cx| {
            let search = catalog.read(cx).search();
            crate::ui::components::localize_placeholder(
                &search,
                tr!("profiles.search_applications"),
                window,
                cx,
            );
            let choices = model
                .coverage
                .choices(
                    model.editing_app.as_ref(),
                    model.profiles.iter().any(|profile| profile.app.is_games()),
                    catalog.read(cx),
                    cx,
                );
            add_app_content(id_base, &choices, &catalog, &icons, &actions, pal, cx)
        })
}

fn add_app_content(
    id_base: &'static str,
    choices: &AddAppChoices,
    catalog: &Entity<AppCatalogPicker>,
    icons: &ProfileIconCache,
    actions: &ProfileScopeActions,
    pal: Palette,
    cx: &mut Context<PopoverState>,
) -> gpui::Div {
    let popover = cx.entity().downgrade();
    let catalog_state = catalog.read(cx);
    let search = catalog_state.search();
    let query = search.read(cx).value().trim().to_lowercase();
    let show_applications = catalog_state.expanded() || !query.is_empty();
    let list_scroll = catalog_state.list_scroll();
    let browse_error = catalog_state.browse_error();
    catalog.update(cx, |picker, cx| {
        for choice in &choices.recent {
            picker.ensure_icon(&choice.icon, cx);
        }
    });
    let matching_row = |choice: &ProfileChoice| {
        profile_matches_query(choice, &query).then(|| {
            let icon = icons.state(&choice.icon);
            application_row(
                id_base,
                choice.clone(),
                icon,
                actions.clone(),
                pal,
                popover.clone(),
            )
        })
    };
    let games_row = choices.games.as_ref().and_then(matching_row);
    let recent_rows = choices
        .recent
        .iter()
        .filter_map(matching_row)
        .collect::<Vec<_>>();
    let application_rows = matching_applications(&choices.catalog, &query);
    let no_matches = matches!(&choices.catalog, CatalogPresentation::Ready(_))
        && application_rows.is_empty()
        && (query.is_empty() || recent_rows.is_empty());
    let catalog_for_toggle = catalog.clone();
    let list_catalog = catalog.clone();
    let list_popover = popover.clone();
    let list_len = application_rows.len();
    let application_rows = Arc::new(application_rows);

    compact_panel(pal)
        .w(px(320.))
        .child(title(tr!("profiles.add_app_profile"), pal))
        .child(divider(pal))
        .child(
            control_input(&search)
                .cleanable(true)
                .prefix(IconName::Search),
        )
        .children(games_row)
        .when(!recent_rows.is_empty(), |card| {
            card.child(recent_heading(pal))
        })
        .children(recent_rows)
        .child(div().pt_1().w_full().child(divider(pal)))
        .child(applications_toggle(
            id_base,
            show_applications,
            catalog_for_toggle,
            pal,
        ))
        .when(
            show_applications && matches!(&choices.catalog, CatalogPresentation::Loading),
            |card| card.child(catalog_message(tr!("profiles.loading_applications"), pal)),
        )
        .when(
            show_applications && matches!(&choices.catalog, CatalogPresentation::Failed),
            |card| {
                card.child(catalog_message(
                    tr!("profiles.application_catalog_unavailable"),
                    pal,
                ))
            },
        )
        .when(show_applications && list_len > 0, |card| {
            card.child(catalog_list(
                id_base,
                application_rows,
                list_catalog,
                actions.clone(),
                list_popover,
                &list_scroll,
                pal,
            ))
        })
        .when(show_applications && no_matches, |card| {
            card.child(catalog_message(tr!("profiles.no_applications_found"), pal))
        })
        .when(browse::AVAILABLE, |card| {
            card.child(choose_file_section(
                id_base,
                browse_error,
                actions,
                catalog,
                popover,
                pal,
            ))
        })
}

fn recent_heading(pal: Palette) -> gpui::Div {
    div()
        .px_2()
        .pt_2()
        .pb_1()
        .text_caption()
        .text_color(pal.text_muted)
        .child(tr!("profiles.recent_applications"))
}

fn choose_file_section(
    id_base: &'static str,
    error: Option<BrowseError>,
    actions: &ProfileScopeActions,
    catalog: &Entity<AppCatalogPicker>,
    popover: WeakEntity<PopoverState>,
    pal: Palette,
) -> gpui::Div {
    v_flex()
        .w_full()
        .child(div().pt_1().w_full().child(divider(pal)))
        .child(choose_file_row(
            id_base,
            actions.clone(),
            catalog.downgrade(),
            popover,
        ))
        .when_some(error, |section, error| {
            section.child(catalog_message(
                match error {
                    BrowseError::NotAnExecutable => tr!("profiles.choose_file_rejected"),
                    BrowseError::DialogFailed => tr!("profiles.choose_file_failed"),
                },
                pal,
            ))
        })
}

fn choose_file_row(
    id_base: &'static str,
    actions: ProfileScopeActions,
    catalog: WeakEntity<AppCatalogPicker>,
    popover: WeakEntity<PopoverState>,
) -> MenuRow {
    MenuRow::new(format!("{id_base}:choose-application-file"))
        .child(
            h_flex()
                .min_w_0()
                .gap_2()
                .child(
                    // The same icon slot as the toggle and the application rows above.
                    h_flex()
                        .w(px(ROW_ICON_EDGE))
                        .flex_none()
                        .justify_center()
                        .child(Icon::new(IconName::FolderOpen).size_4()),
                )
                .child(div().truncate().child(tr!("profiles.choose_file"))),
        )
        .debug_selector(move || format!("{id_base}:choose-application-file"))
        .on_click(move |_event, window, cx| {
            catalog
                .update(cx, AppCatalogPicker::clear_browse_error)
                .ok();
            browse::choose_application(
                actions.clone(),
                catalog.clone(),
                popover.clone(),
                window,
                cx,
            );
        })
}

fn catalog_list(
    id_base: &'static str,
    rows: Arc<Vec<ProfileChoice>>,
    catalog: Entity<AppCatalogPicker>,
    actions: ProfileScopeActions,
    popover: WeakEntity<PopoverState>,
    scroll: &UniformListScrollHandle,
    pal: Palette,
) -> gpui::Div {
    let count = rows.len();
    div()
        .relative()
        .h(px(application_list_height(count)))
        .w_full()
        .child(
            uniform_list(format!("{id_base}:application-catalog-list"), count, {
                move |visible_range, _window, cx| {
                    catalog.update(cx, |picker, cx| {
                        visible_range
                            .map(|index| {
                                let choice = rows[index].clone();
                                picker.ensure_icon(&choice.icon, cx);
                                let icon = picker.icon_state(&choice.icon);
                                application_row(
                                    id_base,
                                    choice,
                                    icon,
                                    actions.clone(),
                                    pal,
                                    popover.clone(),
                                )
                            })
                            .collect::<Vec<_>>()
                    })
                }
            })
            .track_scroll(scroll)
            .h_full()
            .w_full(),
        )
        .vertical_scrollbar(scroll)
}

fn applications_toggle(
    id_base: &'static str,
    expanded: bool,
    catalog: Entity<AppCatalogPicker>,
    pal: Palette,
) -> impl IntoElement {
    BaseButton::new(format!("{id_base}:all-applications-toggle"))
        .role(Role::Button)
        .aria_expanded(expanded)
        .w_full()
        .flex()
        .items_center()
        .justify_start()
        .gap_2()
        .px_2()
        .py_1p5()
        .rounded(pal.control_radius)
        .text_body()
        // Muted while collapsed so the section control reads apart from the
        // application rows; primary once open, over the accent fill.
        .text_color(if expanded {
            pal.text_primary
        } else {
            pal.text_muted
        })
        .selected_fill(expanded)
        .pressable_fill(expanded, pal)
        .focus_visible(move |style| style.focus_ring(pal))
        .child(
            // The chevron sits centred in a row-icon-wide slot so the label
            // starts where the application names below do.
            h_flex()
                .w(px(ROW_ICON_EDGE))
                .flex_none()
                .justify_center()
                .child(
                    Icon::new(if expanded {
                        IconName::ChevronDown
                    } else {
                        IconName::ChevronRight
                    })
                    .size_4(),
                ),
        )
        .child(tr!("profiles.all_applications"))
        .on_click(move |_event, _window, cx| {
            catalog.update(cx, AppCatalogPicker::toggle_expanded);
        })
}

/// Empty while there is no catalog to search.
fn matching_applications(catalog: &CatalogPresentation, query: &str) -> Vec<ProfileChoice> {
    match catalog {
        CatalogPresentation::Ready(applications) => applications
            .iter()
            .filter(|choice| profile_matches_query(choice, query))
            .cloned()
            .collect(),
        CatalogPresentation::Loading | CatalogPresentation::Failed => Vec::new(),
    }
}

fn profile_matches_query(choice: &ProfileChoice, query: &str) -> bool {
    query.is_empty()
        || choice.name.to_lowercase().contains(query)
        || choice.app.to_lowercase().contains(query)
}

fn application_row(
    id_base: &'static str,
    choice: ProfileChoice,
    icon: ApplicationIconState,
    actions: ProfileScopeActions,
    pal: Palette,
    popover: WeakEntity<PopoverState>,
) -> gpui::Div {
    let app = choice.app.clone();
    let row_id = format!("{id_base}:catalog-app:{app}");
    let caption = if app.is_games() {
        tr!("profiles.games_caption").to_string()
    } else {
        app.to_string()
    };
    let aria_label = format!("{}: {caption}", choice.name);
    div().h(px(APP_ROW_H)).child(
        MenuRow::new(row_id.clone())
            .role(Role::MenuItem)
            .aria_label(aria_label)
            .debug_selector(move || row_id.clone())
            .child(
                h_flex()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .child(application_mark(icon, &choice.name, ROW_ICON_EDGE, pal))
                    .child(
                        v_flex()
                            .min_w_0()
                            .child(div().truncate().text_body().child(choice.name))
                            .child(
                                div()
                                    .truncate()
                                    .text_caption()
                                    .text_color(pal.text_muted)
                                    .child(caption),
                            ),
                    ),
            )
            .on_click(move |_event, window, cx| {
                if app.is_games() {
                    actions.add_games(cx);
                } else {
                    actions.select(Some(app.clone()), cx);
                }
                if let Some(popover) = popover.upgrade() {
                    popover.update(cx, |state, cx| state.dismiss(window, cx));
                }
            }),
    )
}

fn catalog_message(message: gpui::SharedString, pal: Palette) -> impl IntoElement {
    div()
        .px_2()
        .py_2()
        .text_caption()
        .text_color(pal.text_muted)
        .child(message)
}

fn application_list_height(rows: usize) -> f32 {
    match rows.min(6) {
        0 => 0.,
        1 => APP_ROW_H,
        2 => APP_ROW_H * 2.,
        3 => APP_ROW_H * 3.,
        4 => APP_ROW_H * 4.,
        5 => APP_ROW_H * 5.,
        _ => APP_ROW_H * 6.,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::{
        Context, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _, Render,
        ScrollDelta, ScrollEvent, Styled as _, TestAppContext, TouchPhase, Window, div, point, px,
        uniform_list,
    };
    use gpui_kit::component::button::Button;
    use gpui_kit::component::popover::Popover;

    use super::APP_ROW_H;
    use crate::features::binding_editor::compact_panel;
    use crate::ui::components::MenuRow;
    use crate::ui::theme;

    /// Rows record activation instead of touching `AppState`.
    struct PickerScrollHarness {
        clicked: Rc<RefCell<Option<usize>>>,
    }

    impl Render for PickerScrollHarness {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let pal = theme::palette(cx);
            let clicked = self.clicked.clone();
            Popover::new("add-app-popover")
                .appearance(false)
                .trigger(Button::new("add-app-profile").label("Add app"))
                .content(move |_state, _window, _cx| {
                    let clicked = clicked.clone();
                    compact_panel(pal).w(px(320.)).child(
                        uniform_list(
                            "application-catalog-list",
                            30,
                            move |range, _window, _cx| {
                                range
                                    .map(|index| {
                                        let clicked = clicked.clone();
                                        div()
                                            .h(px(APP_ROW_H))
                                            .debug_selector(move || format!("app-row-{index}"))
                                            .child(
                                                MenuRow::new(("catalog-app", index))
                                                    .child(format!("App {index}"))
                                                    .on_click(move |_, _, _| {
                                                        clicked.replace(Some(index));
                                                    }),
                                            )
                                    })
                                    .collect::<Vec<_>>()
                            },
                        )
                        .h(px(APP_ROW_H * 6.))
                        .w_full(),
                    )
                })
        }
    }

    #[gpui::test]
    fn catalog_list_scrolls_inside_the_picker_popover(cx: &mut TestAppContext) {
        let _locale = crate::services::i18n::LOCALE_LOCK.lock().unwrap();
        cx.update(gpui_kit::init);
        let clicked: Rc<RefCell<Option<usize>>> = Rc::default();
        let (_, cx) = cx.add_window_view({
            let clicked = clicked.clone();
            move |_, _| PickerScrollHarness { clicked }
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        // The deferred popup captures its anchor first and paints the content on the
        // following frame.
        cx.simulate_click(point(px(20.), px(10.)), Modifiers::default());
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.update(|window, cx| window.draw(cx).clear(cx));

        let first_row = cx
            .debug_bounds("app-row-0")
            .expect("the catalog list renders in the popover");
        let cursor = first_row.center();
        cx.simulate_click(cursor, Modifiers::default());
        assert_eq!(*clicked.borrow(), Some(0));

        cx.simulate_event(ScrollEvent {
            position: cursor,
            delta: ScrollDelta::Lines(point(0., -5.)),
            modifiers: Modifiers::default(),
            touch_phase: TouchPhase::Moved,
            source: gpui::ScrollSource::Pointer,
        });
        cx.update(|window, cx| window.draw(cx).clear(cx));

        assert_ne!(
            cx.debug_bounds("app-row-0"),
            Some(first_row),
            "wheel over the catalog list must scroll it"
        );
        cx.simulate_click(cursor, Modifiers::default());
        assert_ne!(
            *clicked.borrow(),
            Some(0),
            "after scrolling a different row sits under the cursor"
        );
    }
}
