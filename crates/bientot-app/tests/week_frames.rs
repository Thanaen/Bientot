//! Times the week window on the CPU (docs/perf/week-frames.md): its opening up to the first
//! frame, then a full redraw, for each demo week that stores segments, with each segment cut
//! into 1, 4 and 16 pieces. No renderer is set, so a frame stops at the scene that the GPU would
//! draw. It needs the headless GPUI of the `screenshots` feature.
#![cfg(all(feature = "screenshots", target_os = "linux"))]

use std::sync::Arc;
use std::time::{Duration, Instant};

use bientot_app::assets::{self, Assets};
use bientot_app::demo::{self, DemoHost};
use bientot_app::strings::Language;
use bientot_app::theme::{ThemeMode, size as token};
use bientot_app::week::{Segment, WeekTimeline};
use bientot_app::week_view::{self, WeekView};
use bientot_core::demo::DemoScenario;
use bientot_domain::intervals::UtcInterval;
use gpui::{AppContext as _, HeadlessAppContext, size};

#[test]
#[ignore = "a measurement, not a check"]
fn measure_week_frames() {
    const RUNS: usize = 5;
    const FRAMES: u32 = 100;
    let text_system = Arc::new(gpui_wgpu::CosmicTextSystem::new_without_system_fonts(
        assets::FONT_FAMILY,
    ));
    let mut cx = HeadlessAppContext::with_asset_source(text_system, Arc::new(Assets));
    cx.update(|cx| {
        cx.set_global(ThemeMode::Light);
        cx.set_global(Language::French);
        assets::load_fonts(cx).unwrap();
        week_view::bind_keys(cx);
    });
    println!("| Week | Pieces | Segments | Opening | Redraw |");
    println!("| --- | --- | --- | --- | --- |");
    for pieces in [1, 4, 16] {
        for scenario in [
            DemoScenario::HistoryWeek,
            DemoScenario::ProblemPeriods,
            DemoScenario::FragmentedDay,
        ] {
            let mut week = read_week(scenario);
            for day in &mut week.days {
                day.segments = day
                    .segments
                    .iter()
                    .flat_map(|segment| cut(segment, pieces))
                    .collect();
            }
            let segments: usize = week.days.iter().map(|day| day.segments.len()).sum();
            let mut openings = Vec::new();
            let mut redraws = Vec::new();
            for _ in 0..RUNS {
                let started = Instant::now();
                let window = cx
                    .open_window(
                        size(token::WEEK_WINDOW_WIDTH, token::WEEK_WINDOW_HEIGHT),
                        |window, cx| {
                            cx.new(|cx| {
                                WeekView::new(Some(week.clone()), Language::French, window, cx)
                            })
                        },
                    )
                    .unwrap();
                cx.run_until_parked();
                openings.push(started.elapsed());
                let started = Instant::now();
                for _ in 0..FRAMES {
                    cx.update_window(window.into(), |_, window, _| window.refresh())
                        .unwrap();
                    cx.run_until_parked();
                }
                redraws.push(started.elapsed() / FRAMES);
                cx.update_window(window.into(), |_, window, _| window.remove_window())
                    .unwrap();
                cx.run_until_parked();
            }
            println!(
                "| {} | {pieces} | {segments} | {} | {} |",
                demo::slug(scenario),
                summary(openings),
                summary(redraws)
            );
        }
    }
}

fn read_week(scenario: DemoScenario) -> WeekTimeline {
    let directory = demo::throwaway_directory();
    let week = DemoHost::open(scenario, &directory).and_then(|mut host| {
        host.refresh(Language::French)?;
        host.week()
    });
    std::fs::remove_dir_all(&directory).ok();
    week.unwrap()
}

/// `segment` cut into `pieces` of the same kind and length, end to end.
fn cut(segment: &Segment, pieces: i32) -> Vec<Segment> {
    let step = segment.interval.duration() / pieces;
    (0..pieces)
        .map(|index| {
            let from = segment.interval.start() + step * index;
            let to = if index + 1 == pieces {
                segment.interval.end()
            } else {
                from + step
            };
            let mut piece = segment.clone();
            piece.interval = UtcInterval::new(from, to).expect("a demo segment outlasts 16 ns");
            piece.length = segment.length / pieces as f32;
            piece.start = segment.start + piece.length * index as f32;
            piece.local_start = segment.local_start + step * index;
            piece.local_end = piece.local_start + (to - from);
            piece
        })
        .collect()
}

/// The median and the range of `times`.
fn summary(mut times: Vec<Duration>) -> String {
    times.sort();
    format!(
        "{:.2?} ({:.2?} to {:.2?})",
        times[times.len() / 2],
        times[0],
        times[times.len() - 1]
    )
}
