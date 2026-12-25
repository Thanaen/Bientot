//! The graphics GPUI draws its windows with, held only while a window needs them.
//!
//! On Windows, GPUI creates its Direct3D devices as the app starts, and a thread of its own then
//! wakes at every refresh of the screen for as long as it holds them, windows or not: 240 times
//! per second on a 240 Hz screen, for an app that spends the day in the notification area
//! (docs/perf/wakeups-at-rest-windows.md). So Bientôt starts without them, takes them as a
//! window opens, and gives them back once none has been open for a while. Elsewhere GPUI has no
//! such thread, and nothing here changes how it runs.

use std::rc::Rc;
use std::time::Duration;

use bientot_core::diagnostics::{DiagnosticEvent, DiagnosticLogLevel};
use gpui::{
    App, Application, Entity, Global, GraphicalEnvironment, Render, Task, Window, WindowHandle,
    WindowOptions, WindowingRequest,
};

use crate::{host, platform};

/// How long the graphics outlive the last window: a flyout opened again soon, or a window opened
/// from a flyout that closes, finds them ready.
const KEEP: Duration = Duration::from_secs(10);

/// Asks GPUI to take the graphics or to give them back.
type Request = Rc<dyn Fn(WindowingRequest, &App) -> Task<anyhow::Result<()>>>;

struct Graphics {
    request: Request,
    /// Gives the graphics back, unless a window opens first.
    release: Option<Task<()>>,
}

impl Global for Graphics {}

/// `application`, started without graphics where it can take them later.
pub fn start_without(application: Application) -> Application {
    if platform::HOLDS_GRAPHICS_WITHOUT_WINDOWS {
        application.with_windowing(WindowingRequest::Headless)
    } else {
        application
    }
}

/// Follows the windows from now on. Before any window opens.
pub fn install(cx: &mut App) {
    if platform::HOLDS_GRAPHICS_WITHOUT_WINDOWS {
        follow(
            Rc::new(|request, cx| {
                let wanted = matches!(request, WindowingRequest::Windowed(_));
                // GPUI refuses to take what it holds, as after a hover that a click follows.
                if cx.graphical_environment().is_some() == wanted {
                    return Task::ready(Ok(()));
                }
                cx.request_windowing(request)
            }),
            cx,
        );
    }
}

fn follow(request: Request, cx: &mut App) {
    cx.set_global(Graphics {
        request,
        release: None,
    });
    cx.on_window_closed(|cx, _| release_later(cx)).detach();
}

/// [`App::open_window`], with the graphics it needs. Every window of Bientôt opens through it.
pub fn open_window<V: 'static + Render>(
    options: WindowOptions,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
    cx: &mut App,
) -> anyhow::Result<WindowHandle<V>> {
    take(cx);
    let opened = cx.open_window(options, build);
    if opened.is_err() {
        release_later(cx);
    }
    opened
}

/// Takes the graphics ahead of a window likely to open, as when the pointer reaches the tray icon:
/// creating them takes about 100 ms, which the click then does not wait for.
pub fn prepare(cx: &mut App) {
    take(cx);
    release_later(cx);
}

fn take(cx: &mut App) {
    if !cx.has_global::<Graphics>() {
        return;
    }
    cx.global_mut::<Graphics>().release = None;
    if cx.windows().is_empty() {
        ask(
            WindowingRequest::Windowed(GraphicalEnvironment::detect()),
            cx,
        );
    }
}

/// Makes `request` to GPUI. When the graphics cannot be created, the window that needs them fails to
/// open without saying why: this event in the log does. The error's message stays out, as the log
/// redacts every message.
fn ask(request: WindowingRequest, cx: &mut App) {
    let asked = (cx.global::<Graphics>().request.clone())(request, cx);
    cx.spawn(async |cx| {
        if asked.await.is_err() {
            cx.update(|cx| {
                host::log(
                    DiagnosticLogLevel::Error,
                    DiagnosticEvent::GraphicsFailed,
                    &[],
                    cx,
                );
            });
        }
    })
    .detach();
}

/// Gives the graphics back after [`KEEP`], unless a window is open or opens meanwhile.
fn release_later(cx: &mut App) {
    if !cx.has_global::<Graphics>() || !cx.windows().is_empty() {
        return;
    }
    let release = cx.spawn(async |cx| {
        crate::timer::after(cx.background_executor(), KEEP).await;
        cx.update(|cx| {
            if cx.windows().is_empty() {
                ask(WindowingRequest::Headless, cx);
            }
        });
    });
    cx.global_mut::<Graphics>().release = Some(release);
}

#[cfg(all(test, feature = "screenshots"))]
mod tests {
    use std::cell::RefCell;

    use gpui::{AppContext as _, Empty, TestAppContext};

    use super::*;

    struct Blank;

    impl Render for Blank {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            Empty
        }
    }

    /// The requests made to GPUI, true for the graphics taken and false for given back.
    fn followed(cx: &mut TestAppContext) -> Rc<RefCell<Vec<bool>>> {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let recorded = requests.clone();
        cx.update(|cx| {
            follow(
                Rc::new(move |request, _| {
                    recorded
                        .borrow_mut()
                        .push(matches!(request, WindowingRequest::Windowed(_)));
                    Task::ready(Ok(()))
                }),
                cx,
            );
        });
        requests
    }

    fn open(cx: &mut TestAppContext) -> WindowHandle<Blank> {
        cx.update(|cx| open_window(WindowOptions::default(), |_, cx| cx.new(|_| Blank), cx))
            .unwrap()
    }

    fn close(window: WindowHandle<Blank>, cx: &mut TestAppContext) {
        window
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.run_until_parked();
    }

    fn wait(duration: Duration, cx: &mut TestAppContext) {
        cx.executor().advance_clock(duration);
        cx.run_until_parked();
    }

    #[gpui::test]
    fn the_graphics_are_held_only_while_a_window_needs_them(cx: &mut TestAppContext) {
        let requests = followed(cx);
        wait(KEEP * 2, cx);
        assert!(requests.borrow().is_empty(), "nothing opened yet");

        let (first, second) = (open(cx), open(cx));
        close(first, cx);
        wait(KEEP * 2, cx);
        assert_eq!(*requests.borrow(), [true], "a window is still open");

        close(second, cx);
        assert_eq!(*requests.borrow(), [true], "kept for a window soon after");
        wait(KEEP, cx);
        assert_eq!(*requests.borrow(), [true, false]);

        open(cx);
        assert_eq!(*requests.borrow(), [true, false, true]);
    }

    #[gpui::test]
    fn a_window_opened_soon_after_the_last_keeps_the_graphics(cx: &mut TestAppContext) {
        let requests = followed(cx);
        let window = open(cx);
        close(window, cx);
        wait(KEEP / 2, cx);
        open(cx);
        wait(KEEP * 2, cx);
        assert!(!requests.borrow().contains(&false));
    }

    #[gpui::test]
    fn a_hover_takes_the_graphics_and_gives_them_back_without_a_click(cx: &mut TestAppContext) {
        let requests = followed(cx);
        cx.update(prepare);
        assert_eq!(*requests.borrow(), [true]);
        wait(KEEP, cx);
        assert_eq!(*requests.borrow(), [true, false]);

        cx.update(prepare);
        open(cx);
        wait(KEEP * 2, cx);
        assert_eq!(requests.borrow().last(), Some(&true), "the click came");
    }
}
