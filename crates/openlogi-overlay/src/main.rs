//! Lightweight GPUI host for the cursor-centred Actions Ring, the notices the
//! agent posts, and its transient keyboard indicators.
//!
//! This process is a pure IPC client. The agent owns HID++, session validation,
//! haptic output, and action execution; the overlay only renders the
//! agent-snapshotted actions and reports hover/activate/cancel interactions,
//! and draws whichever notices and indicators the agent says are current.

#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

// `t!` resolves against a backend the invoking crate must generate itself, so
// both binaries expand `i18n!` over the one catalog in `openlogi-ui` — the same
// crate this one already depends on for locale negotiation.
rust_i18n::i18n!("../openlogi-ui/locales", fallback = "en");

mod backlight;
mod ipc;
mod lock_key;
#[cfg(target_os = "macos")]
mod microphone;
mod notice;
mod platform;
mod ring;
mod session;
mod slider;
#[cfg(target_os = "macos")]
mod warm_up;
mod windowing;

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use anyhow::Result;
use gpui::Task;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};
use tracing::{debug, warn};

use openlogi_core::action_ring::DISPLAY_LIFETIME;
use openlogi_ipc::ActionRingSessionId;

use crate::ipc::OverlayCommand;
use crate::notice::NoticeShelf;
use crate::platform::RingPlacement;
use crate::ring::Geometry;
use crate::session::{
    ClickAwaySession, claim_the_role, close_all_ring_windows, close_ring_windows,
    fade_all_ring_windows, fade_ring_windows, spawn_click_away_dismissal,
};

fn main() -> Result<()> {
    openlogi_core::logging::init_stderr();

    openlogi_core::locale::activate(None);
    // Held for the whole run: dropping it hands the role to the replacement.
    let _tenancy = claim_the_role()?;
    let ipc::Handle {
        invocations,
        mut backlights,
        mut notices,
        mut lock_keys,
        #[cfg(target_os = "macos")]
        microphone,
        commands,
    } = ipc::spawn();

    // gpui-pre 0.3.4 never released a window's AccessKit adapter, and the
    // adapter kept the window's view, renderer and Metal surfaces alive, so
    // every ring the overlay opened stayed in memory (#1741). The ring exposes no
    // accessibility roles, so the overlay runs without AccessKit.
    let mut app = gpui::Application::new_inaccessible(gpui_platform::current_platform(false))
        .with_assets(openlogi_ui::action_icons::ActionIcons);
    // Application construction establishes GPUI's NSApplication subclass.
    // Asking AppKit for its singleton sooner creates a plain NSApplication,
    // which lacks the `platform` ivar GPUI needs. Set Accessory policy now:
    // GPUI owns the singleton, but `app.run` has not finished launching yet.
    platform::configure_application();
    app = app.with_quit_mode(gpui::QuitMode::Explicit);
    if let Some(mode) = windowing::initial() {
        app = app.with_windowing(mode);
    }
    app.run(move |cx| {
        // GPUI's didFinishLaunching callback resets the policy to Regular.
        // Reapply the helper policy after that reset, without constructing
        // NSApplication before GPUI has installed its subclass.
        platform::configure_application();
        windowing::install(cx);
        let live_session = Arc::new(ClickAwaySession::new());
        spawn_click_away_dismissal(cx, Arc::clone(&live_session));
        let shelf = Rc::new(RefCell::new(NoticeShelf::default()));
        cx.spawn(async move |cx| {
            while let Some(observed) = notices.recv().await {
                openlogi_core::locale::activate(observed.language.as_deref());
                // Connect before the shelf records the list as shown, so a
                // list that could not be shown is still new the next time.
                if !observed.notices.is_empty()
                    && let Err(error) = cx.update(windowing::connect).await
                {
                    warn!(%error, "could not connect to the display for a notice");
                    continue;
                }
                let Some(cards) = shelf.borrow_mut().observe(observed.notices) else {
                    continue;
                };
                cx.update(|cx| notice::present(cx, &shelf, cards));
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            // The agent's timer is the indicator's only clock: it reports
            // nothing showing when the time is up, or when it is gone.
            while let Some(observed) = lock_keys.recv().await {
                openlogi_core::locale::activate(observed.language.as_deref());
                if observed.shown.is_some()
                    && let Err(error) = cx.update(windowing::connect).await
                {
                    warn!(%error, "could not connect to the display for a lock-key indicator");
                    continue;
                }
                lock_key::present(cx, observed.shown).await;
            }
        })
        .detach();
        #[cfg(target_os = "macos")]
        microphone::spawn(cx, microphone);
        cx.spawn(async move |cx| {
            #[cfg(target_os = "macos")]
            warm_up::warm_up(cx).await;
            show_rings(cx, invocations, commands, live_session).await;
        })
        .detach();
        cx.spawn(async move |cx| {
            while let Some(observation) = backlights.recv().await {
                debug!(
                    level = %observation.current_level,
                    visible = observation.visible,
                    "backlight observation received"
                );
                if observation.visible
                    && let Err(error) = cx.update(windowing::connect).await
                {
                    warn!(%error, "could not connect to the display for the backlight indicator");
                    continue;
                }
                backlight::present(cx, &observation).await;
            }
        })
        .detach();
    });
    Ok(())
}

/// Draws each ring the agent reports, and its changes, until the agent is gone.
async fn show_rings(
    cx: &mut gpui::AsyncApp,
    mut invocations: UnboundedReceiver<Option<openlogi_ipc::ActionRingInvocation>>,
    commands: UnboundedSender<OverlayCommand>,
    live_session: Arc<ClickAwaySession>,
) {
    let mut shown: Option<ShownRing> = None;
    while let Some(observed) = invocations.recv().await {
        // No ring is what a dismissal looks like. The agent has already forgotten the
        // session, so there is nothing to acknowledge either.
        let Some(invocation) = observed else {
            cx.update(fade_all_ring_windows);
            continue;
        };
        openlogi_core::locale::activate(invocation.language.as_deref());
        let refreshed = cx.update(|cx| ring::refresh(cx, &invocation));
        let known = shown
            .as_mut()
            .filter(|shown| shown.session_id == invocation.session_id);
        if let Some(shown) = known {
            // Turning a slider starts the time over, as it does in the
            // agent, but leaving one does not.
            if refreshed && invocation.value.is_some() {
                shown.timeout = Some(spawn_display_timeout(cx, invocation.session_id, &commands));
            }
            // A newer state of a ring that was closed here in the meantime
            // must not open it again.
            continue;
        }
        let timeout = show_ring(cx, &invocation, &commands, &live_session).await;
        shown = Some(ShownRing {
            session_id: invocation.session_id,
            timeout,
        });
    }
}

/// The ring opened last, which the user may have closed since.
struct ShownRing {
    session_id: ActionRingSessionId,
    /// Closes the ring when its time is up. Replacing it starts the time over.
    timeout: Option<Task<()>>,
}

/// Answers the timer that closes the ring.
async fn show_ring(
    cx: &mut gpui::AsyncApp,
    invocation: &openlogi_ipc::ActionRingInvocation,
    commands: &UnboundedSender<OverlayCommand>,
    live_session: &Arc<ClickAwaySession>,
) -> Option<Task<()>> {
    if let Err(error) = cx.update(windowing::connect).await {
        warn!(%error, "could not connect to the display for the Actions Ring");
        let _ = commands.send(OverlayCommand::Cancel {
            session_id: invocation.session_id,
        });
        return None;
    }
    // The next observation waits until this ring is open, so a
    // dismissal always finds the windows it has to close.
    present_ring_invocation(cx, invocation, commands, live_session).await
}

fn spawn_display_timeout(
    cx: &gpui::AsyncApp,
    session_id: ActionRingSessionId,
    commands: &UnboundedSender<OverlayCommand>,
) -> Task<()> {
    let commands = commands.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(DISPLAY_LIFETIME).await;
        if cx.update(|cx| fade_ring_windows(cx, session_id)) {
            let _ = commands.send(OverlayCommand::Cancel { session_id });
        }
    })
}

/// Repositions, redraws off screen, and orders front outside `App::update` so
/// GPUI's native callbacks can borrow `App` cleanly.
#[cfg(target_os = "macos")]
async fn present_ring_invocation(
    cx: &mut gpui::AsyncApp,
    invocation: &openlogi_ipc::ActionRingInvocation,
    commands: &UnboundedSender<OverlayCommand>,
    live_session: &Arc<ClickAwaySession>,
) -> Option<Task<()>> {
    let session_id = invocation.session_id;
    let geometry = Geometry::of(invocation);
    let mut placement = match cx.update(|cx| RingPlacement::capture(cx, geometry)) {
        Ok(placement) => placement,
        Err(error) => {
            cx.update(close_all_ring_windows);
            warn!(%error, "could not locate Actions Ring display");
            let _ = commands.send(OverlayCommand::Cancel { session_id });
            return None;
        }
    };
    let (Some(cocoa_frame), Some(hidden_options)) =
        (placement.cocoa_frame(), placement.hidden_options())
    else {
        cx.update(close_all_ring_windows);
        warn!("could not resolve macOS screen geometry for Actions Ring placement");
        let _ = commands.send(OverlayCommand::Cancel { session_id });
        return None;
    };
    let presented =
        ring::present_reusable(cx, hidden_options, invocation, commands, live_session).await;
    let handle = match presented {
        Ok(handle) => handle,
        Err(error) => {
            warn!(%error, "could not open reusable Actions Ring window");
            let _ = commands.send(OverlayCommand::Cancel { session_id });
            return None;
        }
    };
    let mac_window = handle
        .update(cx, |_, window, _| platform::mac_ring_window(window))
        .ok()
        .flatten();
    if let Some(mac_window) = mac_window {
        mac_window.place_and_show(cocoa_frame);
    }
    Some(spawn_display_timeout(cx, session_id, commands))
}

#[cfg(not(target_os = "macos"))]
async fn present_ring_invocation(
    cx: &mut gpui::AsyncApp,
    invocation: &openlogi_ipc::ActionRingInvocation,
    commands: &UnboundedSender<OverlayCommand>,
    live_session: &Arc<ClickAwaySession>,
) -> Option<Task<()>> {
    let session_id = invocation.session_id;
    let geometry = Geometry::of(invocation);
    let captured = cx.update(|cx| {
        close_all_ring_windows(cx);
        RingPlacement::capture(cx, geometry)
    });
    #[cfg_attr(
        windows,
        expect(unused_mut, reason = "only the Wayland placement drains its openings")
    )]
    let mut placement = match captured {
        Ok(placement) => placement,
        Err(error) => {
            warn!(%error, "could not locate Actions Ring display");
            let _ = commands.send(OverlayCommand::Cancel { session_id });
            return None;
        }
    };
    let primary =
        ring::open_windows(cx, placement.openings(), invocation, commands, live_session).await?;
    if let Err(error) = primary
        .update(cx, |view, window, cx| {
            // Native placement resizes the window inside this
            // update, where GPUI's own resize/move callbacks
            // cannot borrow the app. Resync its viewport and
            // scale, or it keeps rendering at the bootstrap size.
            placement.show(window)?;
            window.bounds_changed(cx);
            view.restart_opening(cx);
            anyhow::Ok(())
        })
        .and_then(std::convert::identity)
    {
        warn!(%error, "could not position Actions Ring window");
        cx.update(|cx| close_ring_windows(cx, session_id));
        let _ = commands.send(OverlayCommand::Cancel { session_id });
        return None;
    }
    Some(spawn_display_timeout(cx, session_id, commands))
}

#[cfg(test)]
mod tests;
