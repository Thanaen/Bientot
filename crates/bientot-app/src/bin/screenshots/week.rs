//! The week of the scenarios that store one, its palette and its bubbles:
//! - `week-<scenario>.png`, the week;
//! - `week-<scenario>-narrow.png`, the week at its minimum width, as Windows Snap leaves it;
//! - `palette-week.png`, the command palette over the history week;
//! - `week-<scenario>-bubble.png`, the bubble of its first slot to settle;
//! - `week-history-week-correction-bubble.png`, the bubble of the history week's meeting;
//! - `week-history-week-gap-bubble.png`, the bubble of Wednesday's gap in the history week;
//! - `adjust-declare-work-week.png`, « Déclarer du temps travaillé… » of that gap's day;
//! - `adjust-declare-work-after.png`, the same of Monday, which has no gap: on the hour after
//!   its work, and `-refresh-pending` once saved without the totals refreshed;
//! - `week-history-week-<bound|locked>-bubble.png`, the bubble of its long lock once answered;
//! - `week-range-<work|extended|lock|short|gaps>.png`, ranges selected on the timeline:
//!   Wednesday's work at 12:00, then stretched over the gap after it while its handle is
//!   dragged, then back to the lock before it; Monday's first gap in the problem periods, six
//!   minutes long, then its gaps up to 13:00;
//! - `week-range-unrecorded.png`, the unrecorded time of the problem periods as « Voir sur la
//!   frise » of the flyout selects its first gap, with the note that links it to the flyout's
//!   total;
//! - `week-range-work-motion-<0|8|17|50|100>.png`, the entrance of the popover a click opens;
//! - `week-range-close.png`, the pointer on the bubble's ×, with its tooltip; a click there,
//!   then a press outside the bubble, each close it;
//! - `week-aim-short.png`, the pointer 10 px beside Wednesday's 15-minute gap, which it still
//!   aims at; `week-aim-cluster.png`, the pointer on the fragmented day's cluster of short
//!   segments; `week-loupe.png`, the loupe a click there opens, with its entrance in
//!   `week-loupe-motion-<0|8|17|50|100>.png`; `week-loupe-aim.png`, the pointer 8 px beside
//!   its first gap, which it still aims at; `week-loupe-picked.png`, the bubble of that gap, its
//!   exact bounds kept;
//! - `week-proposal.png`, the result bar of a correction made the third Wednesday in a row,
//!   which offers to make it an appointment;
//! - `week-appointments.png`, the brackets of three recurring appointments: Monday's cut at the
//!   axis, Thursday's over the sleep it turned into an absence to review and Friday's cut at now;
//!   `-tooltip` with the pointer on Friday's, `-bubble` with Thursday's absence open;
//!   `-tooltip-merged` with the pointer on the one bracket of two appointments whose hours
//!   overlap on Friday.
//! - `week-unseen-sleep-bubble.png`, Linux only: the bubble of Wednesday's gap in the history
//!   week when the computer slept at unknown instants from 07:00 to after it, with the note
//!   that says so (D-026).

use std::time::Duration;

use anyhow::Context as _;
use bientot_app::adjust::window::Opener;
use bientot_app::demo::{self, DemoHost};
use bientot_app::palette_view;
use bientot_app::strings::Language;
use bientot_app::theme::{motion, size as token};
use bientot_app::week::{self, Answer, Edge, Recorded, Segment, SegmentKind, WeekTimeline};
use bientot_app::week_view::WeekView;
use bientot_app::workday::SourceHint;
use bientot_core::demo::DemoScenario;
use bientot_domain::accounting::AdjustmentId;
use bientot_domain::configuration::{
    AppointmentProposal, Occurrence, RecurringAppointment, Settings,
};
use bientot_domain::intervals::UtcInterval;
use gpui::{
    AppContext as _, HeadlessAppContext, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, PlatformInput, Point, Size, WindowHandle, point, px, size,
};
use jiff::civil::{Weekday, time};

use super::platform::Shots;
use super::shared::{adjust_form, demo_day, open_adjust, open_segment, read_demo_week};
use super::{HISTORY_WEEK_MEETING, MENU_FRAMES, capture, capture_entrance};

pub fn capture_weeks(
    cx: &mut HeadlessAppContext,
    language: Language,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    // The scenarios that store a week; the others show an empty one.
    for scenario in [
        DemoScenario::HistoryWeek,
        DemoScenario::ProblemPeriods,
        DemoScenario::FragmentedDay,
    ] {
        let directory = demo::throwaway_directory();
        let read = DemoHost::open(scenario, &directory).and_then(|mut host| {
            host.refresh(language)?;
            Ok((host.week()?, host.correction_time()))
        });
        std::fs::remove_dir_all(&directory).ok();
        let (week, now) = read?;
        let slug = demo::slug(scenario);
        let narrow = cx.open_window(
            size(token::WEEK_WINDOW_MIN_WIDTH, token::WEEK_WINDOW_HEIGHT),
            |window, cx| cx.new(|cx| WeekView::new(Some(week.clone()), language, window, cx)),
        )?;
        capture(
            cx,
            narrow.into(),
            &output.join(format!("week-{slug}-narrow.png")),
        )?;
        let opening = week_size(cx);
        let window = cx.open_window(opening, |window, cx| {
            cx.new(|cx| WeekView::new(Some(week), language, window, cx))
        })?;
        capture(cx, window.into(), &output.join(format!("week-{slug}.png")))?;
        if scenario == DemoScenario::HistoryWeek {
            cx.update(|cx| window.update(cx, |view, window, cx| view.open_palette(window, cx)))?;
            capture(cx, window.into(), &output.join("palette-week.png"))?;
            cx.update(|cx| {
                window.update(cx, |_, window, cx| {
                    window.dispatch_action(Box::new(palette_view::Dismiss), cx)
                })
            })?;
        }
        // The bubble of the first slot to settle, as `N` opens it.
        let opened = cx.update(|cx| {
            window.update(cx, |view, _, cx| {
                let state = view.state_mut()?;
                state.settle_next();
                cx.notify();
                state.bubble().map(|_| ())
            })
        })?;
        if opened.is_some() {
            capture(
                cx,
                window.into(),
                &output.join(format!("week-{slug}-bubble.png")),
            )?;
            // The palette opened over a bubble closes it, or the bubble would draw on top.
            let covered = cx.update(|cx| {
                window.update(cx, |view, window, cx| {
                    view.open_palette(window, cx);
                    view.state_mut()
                        .is_some_and(|state| state.bubble().is_some())
                })
            })?;
            anyhow::ensure!(!covered, "the palette left the {slug} bubble open");
            cx.update(|cx| {
                window.update(cx, |_, window, cx| {
                    window.dispatch_action(Box::new(palette_view::Dismiss), cx)
                })
            })?;
        }
        // The bubble of the meeting the demo declared, which offers « Modifier… ».
        if scenario == DemoScenario::HistoryWeek {
            let meeting = AdjustmentId::new(HISTORY_WEEK_MEETING)?;
            open_segment(cx, window, "its meeting", |segment| {
                segment.adjustment_id.as_ref() == Some(&meeting)
            })?;
            capture(
                cx,
                window.into(),
                &output.join(format!("week-{slug}-correction-bubble.png")),
            )?;
            capture_declarations(cx, window, slug, now, language, output)?;
        }
    }
    capture_answered_locks(cx, language, output)?;
    capture_proposal(cx, language, output)?;
    capture_appointments(cx, language, output)?;
    capture_aiming(cx, language, output)?;
    capture_ranges(cx, language, output)?;
    capture_close_button(cx, language, output)
}

/// Where the pointer aims `offset` pixels right of the middle of the open day's segment that
/// `matches`.
/// The week window's size in this run's screenshots.
fn week_size(cx: &mut HeadlessAppContext) -> Size<Pixels> {
    let platform = cx.update(|cx| cx.global::<Shots>().platform);
    size(
        token::WEEK_WINDOW_WIDTH,
        platform.window_height(token::WEEK_WINDOW_HEIGHT),
    )
}

fn beside_segment(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<WeekView>,
    offset: f32,
    matches: impl Fn(&Segment) -> bool,
) -> anyhow::Result<Point<Pixels>> {
    let at = cx.update(|cx| {
        window.update(cx, |view, _, _| {
            let bounds = view.strip_bounds()?;
            let state = view.state_mut()?;
            let day = state.timeline.day(state.focused())?;
            let segment = day.segments.iter().find(|segment| matches(segment))?;
            let (x, w) = week::place(segment.start, segment.length, f32::from(bounds.size.width));
            Some(point(
                bounds.origin.x + px(x + w / 2. + offset),
                bounds.origin.y + bounds.size.height / 2.,
            ))
        })
    })?;
    at.context("the open day draws the segment")
}

/// The pointer moves to `at`, then clicks there when `click`.
fn pointer(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<WeekView>,
    at: Point<Pixels>,
    click: bool,
) -> anyhow::Result<()> {
    let mut inputs = vec![PlatformInput::MouseMove(MouseMoveEvent {
        position: at,
        pressed_button: None,
        modifiers: Modifiers::default(),
    })];
    if click {
        inputs.push(PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        }));
        inputs.push(PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::default(),
            click_count: 1,
        }));
    }
    for input in inputs {
        cx.update_window(window.into(), |_, window, cx| {
            window.dispatch_event(input, cx);
        })?;
        cx.run_until_parked();
    }
    Ok(())
}

/// The pointer on short segments: one standing apart, aimed beside it, then a cluster, the loupe
/// a click on it opens and the bubble of a gap picked there.
fn capture_aiming(
    cx: &mut HeadlessAppContext,
    language: Language,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    let open = |cx: &mut HeadlessAppContext, scenario| -> anyhow::Result<WindowHandle<WeekView>> {
        let week = read_demo_week(scenario, language, &[])?;
        let window = cx.open_window(
            size(token::WEEK_WINDOW_WIDTH, token::WEEK_WINDOW_HEIGHT),
            |window, cx| cx.new(|cx| WeekView::new(Some(week), language, window, cx)),
        )?;
        // A first frame draws the strip the pointer aims at.
        capture_nothing(cx, window)?;
        Ok(window)
    };
    let window = open(cx, DemoScenario::HistoryWeek)?;
    cx.update(|cx| {
        window.update(cx, |view, _, cx| {
            if let Some(state) = view.state_mut() {
                state.select(demo_day(2));
            }
            cx.notify();
        })
    })?;
    capture_nothing(cx, window)?;
    let at = beside_segment(cx, window, 10., |segment| {
        segment.kind == SegmentKind::Gap && segment.start_time() == "14:00"
    })?;
    pointer(cx, window, at, false)?;
    capture(cx, window.into(), &output.join("week-aim-short.png"))?;

    let window = open(cx, DemoScenario::FragmentedDay)?;
    let at = beside_segment(cx, window, 0., |segment| {
        segment.kind == SegmentKind::Work && segment.start_time() == "10:03"
    })?;
    pointer(cx, window, at, false)?;
    capture(cx, window.into(), &output.join("week-aim-cluster.png"))?;
    // The click brings the loupe in.
    pointer(cx, window, at, true)?;
    capture_entrance(
        cx,
        window.into(),
        motion::MENU,
        MENU_FRAMES,
        output,
        "week-loupe",
    )?;
    capture(cx, window.into(), &output.join("week-loupe.png"))?;
    let beside_gap = cx.update(|cx| {
        window.update(cx, |view, _, _| {
            let bounds = view.loupe_strip_bounds()?;
            let loupe = view.state_mut()?.loupe()?;
            let gap = loupe.segments.get(loupe.first)?;
            let (x, w) = week::place(gap.start, gap.length, f32::from(bounds.size.width));
            Some(point(
                bounds.origin.x + px(x + w / 2. + 8.),
                bounds.origin.y + bounds.size.height / 2.,
            ))
        })
    })?;
    pointer(
        cx,
        window,
        beside_gap.context("the loupe draws its strip")?,
        false,
    )?;
    capture(cx, window.into(), &output.join("week-loupe-aim.png"))?;
    let picked = cx.update(|cx| {
        window.update(cx, |view, window, cx| {
            let loupe = view.state_mut()?.loupe()?;
            let gap = loupe.segments.get(loupe.first)?.id;
            view.pick_in_loupe(gap, window, cx);
            Some(())
        })
    })?;
    picked.context("the loupe shows the cluster's first gap")?;
    capture(cx, window.into(), &output.join("week-loupe-picked.png"))?;
    press_outside_closes(cx, window)
}

/// The bubble's × under the pointer, its tooltip naming Échap, then clicked: the bubble closes.
fn capture_close_button(
    cx: &mut HeadlessAppContext,
    language: Language,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    let week = read_demo_week(DemoScenario::HistoryWeek, language, &[])?;
    let window = cx.open_window(
        size(token::WEEK_WINDOW_WIDTH, token::WEEK_WINDOW_HEIGHT),
        |window, cx| cx.new(|cx| WeekView::new(Some(week), language, window, cx)),
    )?;
    let wednesday = demo_day(2);
    open_segment(cx, window, "Wednesday's work at 12:00", |segment| {
        segment.local_start.date() == wednesday && segment.start_time() == "12:00"
    })?;
    capture_nothing(cx, window)?;
    let close = cx
        .update(|cx| {
            window.update(cx, |view, _, _| {
                let bounds = view.strip_bounds()?;
                let width = f32::from(bounds.size.width);
                let start = view.state_mut()?.bubble()?.start * width;
                let popover = f32::from(token::POPOVER_WIDTH);
                let left = start.min(width - popover).max(0.);
                // The last button of the title: the bubble's padding, then half the button.
                Some(point(
                    bounds.origin.x + px(left + popover - 16. - 11.),
                    bounds.bottom() + px(8. + 16. + 12.),
                ))
            })
        })?
        .context("the open day draws its strip")?;
    pointer(cx, window, close, false)?;
    cx.advance_clock(Duration::from_secs(1));
    capture(cx, window.into(), &output.join("week-range-close.png"))?;
    pointer(cx, window, close, true)?;
    let open = cx.update(|cx| {
        window.update(cx, |view, _, _| {
            view.state_mut()
                .is_some_and(|state| state.bubble().is_some())
        })
    })?;
    anyhow::ensure!(!open, "the bubble's × left it open");
    Ok(())
}

/// A press inside the open bubble keeps it; one outside it and the strip closes it, as Échap
/// does.
fn press_outside_closes(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<WeekView>,
) -> anyhow::Result<()> {
    let open = |cx: &mut HeadlessAppContext| -> anyhow::Result<bool> {
        cx.update(|cx| {
            window.update(cx, |view, _, _| {
                view.state_mut()
                    .is_some_and(|state| state.bubble().is_some())
            })
        })
    };
    anyhow::ensure!(open(cx)?, "no bubble is open to close");
    let (inside, outside) = cx
        .update(|cx| {
            window.update(cx, |view, _, _| {
                let bounds = view.strip_bounds()?;
                let width = f32::from(bounds.size.width);
                let start = view.state_mut()?.bubble()?.start * width;
                // The bubble's title, under the range but never past the strip's end.
                let left = start.min(width - f32::from(token::POPOVER_WIDTH)).max(0.);
                Some((
                    point(bounds.origin.x + px(left + 24.), bounds.bottom() + px(24.)),
                    // Under the open day's name.
                    point(bounds.origin.x - px(40.), bounds.bottom() + px(24.)),
                ))
            })
        })?
        .context("the open day draws its strip")?;
    pointer(cx, window, inside, true)?;
    anyhow::ensure!(open(cx)?, "a press inside the bubble closed it");
    pointer(cx, window, outside, true)?;
    anyhow::ensure!(!open(cx)?, "a press outside the bubble left it open");
    Ok(())
}

/// Draws a frame, so that the strip's bounds are known.
fn capture_nothing(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<WeekView>,
) -> anyhow::Result<()> {
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, _| window.refresh())?;
    cx.run_until_parked();
    cx.capture_screenshot(window.into())?;
    Ok(())
}

/// The history week with a recurring appointment on Monday from 7:00 to 9:00, before the axis,
/// on Thursday from 11:00 to 12:00, over its sleep, and on Friday from 17:00 to 19:30, past now;
/// then with two on Friday whose hours overlap, under one bracket.
fn capture_appointments(
    cx: &mut HeadlessAppContext,
    language: Language,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    let week = appointments_week(
        language,
        vec![
            appointment(
                "monday",
                "",
                Weekday::Monday,
                time(7, 0, 0, 0),
                time(9, 0, 0, 0),
            ),
            appointment(
                "thursday",
                "Réunion d’équipe",
                Weekday::Thursday,
                time(11, 0, 0, 0),
                time(12, 0, 0, 0),
            ),
            appointment(
                "friday",
                "",
                Weekday::Friday,
                time(17, 0, 0, 0),
                time(19, 30, 0, 0),
            ),
        ],
    )?;
    let window = cx.open_window(
        size(token::WEEK_WINDOW_WIDTH, token::WEEK_WINDOW_HEIGHT),
        |window, cx| cx.new(|cx| WeekView::new(Some(week), language, window, cx)),
    )?;
    capture(cx, window.into(), &output.join("week-appointments.png"))?;
    point_at_friday_bracket(cx, window)?;
    capture(
        cx,
        window.into(),
        &output.join("week-appointments-tooltip.png"),
    )?;
    open_segment(
        cx,
        window,
        "Thursday's absence in its appointment",
        |segment| segment.is_appointment() && segment.local_start.date() == demo_day(3),
    )?;
    capture(
        cx,
        window.into(),
        &output.join("week-appointments-bubble.png"),
    )?;

    let week = appointments_week(
        language,
        vec![
            appointment(
                "client",
                "Point client",
                Weekday::Friday,
                time(17, 0, 0, 0),
                time(18, 0, 0, 0),
            ),
            appointment(
                "sprint",
                "Revue de sprint",
                Weekday::Friday,
                time(17, 30, 0, 0),
                time(19, 30, 0, 0),
            ),
        ],
    )?;
    let window = cx.open_window(
        size(token::WEEK_WINDOW_WIDTH, token::WEEK_WINDOW_HEIGHT),
        |window, cx| cx.new(|cx| WeekView::new(Some(week), language, window, cx)),
    )?;
    point_at_friday_bracket(cx, window)?;
    capture(
        cx,
        window.into(),
        &output.join("week-appointments-tooltip-merged.png"),
    )
}

fn appointment(
    id: &str,
    name: &str,
    weekday: Weekday,
    start: jiff::civil::Time,
    end: jiff::civil::Time,
) -> RecurringAppointment {
    RecurringAppointment {
        id: id.to_owned(),
        name: name.to_owned(),
        weekday,
        start,
        end,
        enabled: true,
        since: None,
        alternate_weeks_from: None,
        automatic: false,
    }
}

/// The history week once `appointments` are the recurring ones.
fn appointments_week(
    language: Language,
    appointments: Vec<RecurringAppointment>,
) -> anyhow::Result<WeekTimeline> {
    let directory = demo::throwaway_directory();
    let read = DemoHost::open(DemoScenario::HistoryWeek, &directory).and_then(|mut host| {
        let settings = Settings {
            recurring_appointments: appointments,
            ..host.settings().clone()
        };
        host.save_settings(&settings)?;
        host.refresh(language)?;
        host.week()
    });
    std::fs::remove_dir_all(&directory).ok();
    read
}

/// Rests the pointer on the middle of the first bracket of today, Friday, the open day.
fn point_at_friday_bracket(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<WeekView>,
) -> anyhow::Result<()> {
    let pointer = cx.update(|cx| {
        window.update(cx, |view, _, _| {
            let bounds = view.strip_bounds()?;
            let state = view.state_mut()?;
            let friday = state.page().days.into_iter().find(|row| row.is_today)?;
            let marker = friday.markers.first()?;
            let width = f32::from(bounds.size.width);
            Some(point(
                bounds.origin.x + px((marker.start + marker.length / 2.) * width),
                bounds.origin.y
                    - token::APPOINTMENT_MARKER_GAP_FOCUSED
                    - token::APPOINTMENT_MARKER_HEIGHT / 2.,
            ))
        })
    })?;
    let pointer = pointer.context("Friday draws its appointment")?;
    cx.update_window(window.into(), |_, window, cx| {
        window.dispatch_event(
            PlatformInput::MouseMove(MouseMoveEvent {
                position: pointer,
                pressed_button: None,
                modifiers: Modifiers::default(),
            }),
            cx,
        );
    })?;
    cx.run_until_parked();
    Ok(())
}

/// Wednesday's long lock counted as work, its result offering « Compter chaque mercredi… » as
/// if the two Wednesdays before had the same correction.
fn capture_proposal(
    cx: &mut HeadlessAppContext,
    language: Language,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    let week = read_demo_week(DemoScenario::HistoryWeek, language, &[])?;
    let answered = read_demo_week(DemoScenario::HistoryWeek, language, &[Answer::Count])?;
    let window = cx.open_window(
        size(token::WEEK_WINDOW_WIDTH, token::WEEK_WINDOW_HEIGHT),
        |window, cx| cx.new(|cx| WeekView::new(Some(week), language, window, cx)),
    )?;
    let hours = (time(10, 0, 0, 0), time(12, 0, 0, 0));
    let occurrence = |date| Occurrence {
        date,
        start: hours.0,
        end: hours.1,
    };
    let latest = demo_day(2);
    let proposal = AppointmentProposal {
        weekday: Weekday::Wednesday,
        start: hours.0,
        end: hours.1,
        alternate_weeks_from: None,
        occurrences: [14, 7, 0]
            .map(|days| occurrence(latest - jiff::Span::new().days(days)))
            .to_vec(),
    };
    let offered = cx.update(|cx| {
        window.update(cx, |view, _, cx| {
            let state = view.state_mut()?;
            state.settle_next();
            state.choose(Answer::Count)?;
            state.reload(answered, true);
            state.finished(Ok(Recorded {
                saved: Vec::new(),
                recalculated: true,
                proposal: Some(proposal),
            }));
            cx.notify();
            state.info_bar()?.offer.map(|_| ())
        })
    })?;
    offered.context("the result bar offers the appointment")?;
    capture(cx, window.into(), &output.join("week-proposal.png"))
}

/// Ranges selected on the timeline, as a click, a drag and the keyboard leave them.
fn capture_ranges(
    cx: &mut HeadlessAppContext,
    language: Language,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    let open = |cx: &mut HeadlessAppContext, scenario| -> anyhow::Result<WindowHandle<WeekView>> {
        let week = read_demo_week(scenario, language, &[])?;
        let opening = week_size(cx);
        cx.open_window(opening, |window, cx| {
            cx.new(|cx| WeekView::new(Some(week), language, window, cx))
        })
    };
    let change = |cx: &mut HeadlessAppContext,
                  window: WindowHandle<WeekView>,
                  change: &dyn Fn(&mut WeekView)|
     -> anyhow::Result<()> {
        cx.update(|cx| {
            window.update(cx, |view, _, cx| {
                change(view);
                cx.notify();
            })
        })?;
        Ok(())
    };
    let window = open(cx, DemoScenario::HistoryWeek)?;
    let wednesday = demo_day(2);
    open_segment(cx, window, "Wednesday's work at 12:00", |segment| {
        segment.local_start.date() == wednesday && segment.start_time() == "12:00"
    })?;
    capture(cx, window.into(), &output.join("week-range-work.png"))?;
    change(cx, window, &|view| view.replay_bubble_entrance())?;
    capture_entrance(
        cx,
        window.into(),
        motion::MENU,
        MENU_FRAMES,
        output,
        "week-range-work",
    )?;
    change(cx, window, &|view| {
        if let Some(state) = view.state_mut() {
            state.extend(Edge::End);
        }
        view.set_dragging(Some(Edge::End));
    })?;
    capture(cx, window.into(), &output.join("week-range-extended.png"))?;
    change(cx, window, &|view| {
        view.set_dragging(None);
        if let Some(state) = view.state_mut() {
            state.nudge(Edge::End, -1);
            state.nudge(Edge::End, -1);
            state.nudge(Edge::End, -1);
            state.nudge(Edge::Start, -1);
        }
    })?;
    capture(cx, window.into(), &output.join("week-range-lock.png"))?;

    let window = open(cx, DemoScenario::ProblemPeriods)?;
    open_segment(cx, window, "a gap to settle", |segment| {
        segment.kind == SegmentKind::Gap && segment.needs_action
    })?;
    capture(cx, window.into(), &output.join("week-range-short.png"))?;
    change(cx, window, &|view| {
        if let Some(state) = view.state_mut() {
            for _ in 0..4 {
                state.extend(Edge::End);
            }
        }
    })?;
    capture(cx, window.into(), &output.join("week-range-gaps.png"))?;

    let directory = demo::throwaway_directory();
    let hint = DemoHost::open(DemoScenario::ProblemPeriods, &directory)
        .and_then(|mut host| host.refresh(language))
        .map(|day| day.source_hint);
    std::fs::remove_dir_all(&directory).ok();
    let Some(SourceHint::Unrecorded {
        workday, intervals, ..
    }) = hint?
    else {
        anyhow::bail!("the problem periods leave time unrecorded");
    };
    let window = open(cx, DemoScenario::ProblemPeriods)?;
    change(cx, window, &|view| {
        if let Some(state) = view.state_mut() {
            state.show_unrecorded(workday.date, &intervals);
        }
    })?;
    capture(cx, window.into(), &output.join("week-range-unrecorded.png"))
}

/// The bubble of Wednesday's long lock once answered: excluded, its correction stays bound to
/// its review; confirmed, it is locked.
fn capture_answered_locks(
    cx: &mut HeadlessAppContext,
    language: Language,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    for (answer, name) in [(Answer::Exclude, "bound"), (Answer::Count, "locked")] {
        let week = read_demo_week(DemoScenario::HistoryWeek, language, &[answer])?;
        let window = cx.open_window(
            size(token::WEEK_WINDOW_WIDTH, token::WEEK_WINDOW_HEIGHT),
            |window, cx| cx.new(|cx| WeekView::new(Some(week), language, window, cx)),
        )?;
        let wednesday = demo_day(2);
        open_segment(cx, window, "Wednesday's answered lock", |segment| {
            segment.local_start.date() == wednesday && segment.adjustment_id.is_some()
        })?;
        capture(
            cx,
            window.into(),
            &output.join(format!("week-history-week-{name}-bubble.png")),
        )?;
    }
    Ok(())
}

/// Wednesday's gap in the history week and its bubble, then « Déclarer du temps travaillé… »
/// of its day and of Monday, which has no gap.
fn capture_declarations(
    cx: &mut HeadlessAppContext,
    window: WindowHandle<WeekView>,
    slug: &str,
    now: jiff::Timestamp,
    language: Language,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    open_segment(cx, window, "a gap to settle", |segment| {
        segment.kind == SegmentKind::Gap && segment.needs_action
    })?;
    let bubble = output.join(format!("week-{slug}-gap-bubble.png"));
    capture(cx, window.into(), &bubble)?;
    let seeds = cx.update(|cx| {
        window.update(cx, |view, _, _| {
            let state = view.state_mut()?;
            let gap = state.declare_work()?;
            // Monday has no gap: the declaration opens after its work.
            state.select(jiff::civil::date(2026, 8, 31));
            Some([
                ("adjust-declare-work-week", gap),
                ("adjust-declare-work-after", state.declare_work()?),
            ])
        })
    })?;
    for (name, (workday, seed)) in seeds.context("the gap's day takes a declaration")? {
        let form = adjust_form(workday, seed, now, language);
        let window = open_adjust(cx, form.clone(), Opener::Week)?;
        capture(cx, window.into(), &output.join(format!("{name}.png")))?;
        if name == "adjust-declare-work-after" {
            // Saved, the totals not refreshed: the tallest state of a declaration on no slot.
            let mut pending = form;
            pending
                .submit()
                .context("the hour after Monday's work is declared as it opens")?;
            pending.finished(Ok(false));
            let window = open_adjust(cx, pending, Opener::Week)?;
            capture(
                cx,
                window.into(),
                &output.join(format!("{name}-refresh-pending.png")),
            )?;
        }
    }
    Ok(())
}

/// Wednesday's gap in the history week, within a span the computer slept in at instants no log
/// could tell: a state only Linux reaches, without a readable journal.
pub fn capture_unseen_sleep(
    cx: &mut HeadlessAppContext,
    language: Language,
    output: &std::path::Path,
) -> anyhow::Result<()> {
    if cx.update(|cx| !cx.global::<Shots>().platform.linux()) {
        return Ok(());
    }
    let week = read_demo_week(DemoScenario::HistoryWeek, language, &[])?;
    let gap = week
        .days
        .iter()
        .filter(|day| day.date == demo_day(2))
        .flat_map(|day| &day.segments)
        .find(|segment| segment.kind == SegmentKind::Gap && segment.needs_action)
        .context("the history week draws Wednesday's gap")?
        .interval;
    let booted = gap.start() - jiff::SignedDuration::from_hours(7);
    let span = UtcInterval::new(booted, gap.end() + jiff::SignedDuration::from_mins(5))?;
    let week = week.with_unseen_sleep(&[span]);
    let window = cx.open_window(
        size(token::WEEK_WINDOW_WIDTH, token::WEEK_WINDOW_HEIGHT),
        |window, cx| cx.new(|cx| WeekView::new(Some(week), language, window, cx)),
    )?;
    open_segment(cx, window, "Wednesday's gap", |segment| {
        segment.kind == SegmentKind::Gap && segment.interval == gap
    })?;
    capture(
        cx,
        window.into(),
        &output.join("week-unseen-sleep-bubble.png"),
    )
}
