# Frames of the week window

The week window draws a frame each time what it shows changes: a hover, a scroll, a click on a
segment, the entrance of a popover. On the CPU, a frame of a demo week takes 2.5 to 3.2 ms, and
opening the window up to its first frame 6 to 8 ms. About 80 % of a frame is GPUI laying out and
painting the elements of the window, and that cost is spread across the whole list of days. No
change the app could make alone comes near the order of magnitude that these passes aim at, and
a frame already fits well within the 16.7 ms of a 60 Hz screen. So the code is unchanged, and
this file keeps the bench and the numbers.

## How to measure

```sh
cargo test --release -p bientot-app --features screenshots --test week_frames -- --ignored --nocapture
```

The bench (`measure_week_frames` in `crates/bientot-app/tests/week_frames.rs`) reads the week of
each demo scenario that stores one: `history-week`, the week of the screenshots,
`problem-periods`, whose segments wait for an answer, and `fragmented-day`, one day of which
holds a cluster of short segments. It opens the week window at its default size, in French and
the light theme, without a renderer, so a frame stops at the scene that the GPU would draw. It
times the opening (the window, the view and the first frame), then 100 redraws. It does this five
times and prints the median and the range of each. It then does the same with each segment cut
into 4 and into 16 pieces of the same kind, to see how a frame grows with the number of segments.

Two parts of a real frame are not in these numbers. The GPU work runs in the driver, and with
Mesa's software driver it says more about that driver than about the app. The tree for screen
readers is built only once a screen reader asks for it, and the headless window never does.

The time depends on the machine. The numbers below come from a 4-core Intel Xeon at 2.1 GHz,
release build, three runs of the bench.

| Week | Segments | Opening | Redraw |
| --- | --- | --- | --- |
| history-week | 15 | 7.24, 8.00, 7.59 ms | 2.83, 2.92, 2.73 ms |
| problem-periods | 9 | 7.31, 7.55, 7.03 ms | 3.12, 3.21, 2.97 ms |
| fragmented-day | 31 | 5.96, 6.08, 6.16 ms | 2.64, 2.69, 2.45 ms |

Each cell is the median of five runs.

## Where the time goes

A copy of the bench ran under Callgrind, on a release build that kept its symbols, for 20
redraws of `history-week` and `fragmented-day`. `Window::draw` took 90 % of all the instructions
of the run, startup included. Within that run, the layout (`Window::compute_layout`, Taffy's
flexbox) took 54 % and painting the scene 19 %, so about 80 % of a frame. The week's own code
(`WeekView::render` and `WeekPage::project`, which build the elements) took 8 %.

A frame holds about 180 layout nodes. Taffy computes a flex item each time a parent measures it
under other constraints: about 13 times per node and per frame here, because the rows nest flex
containers whose sizes depend on their content.

To see which part costs the most, a temporary build left out one part of the window at a time.
It used the `screenshots` profile (opt-level 3), so its times are a little lower than those of
the release build (opt-level "s").

| Left out | history-week redraw | fragmented-day redraw |
| --- | --- | --- |
| Nothing | 2.36 ms | 2.30 ms |
| The day labels and totals | 1.68 ms (−29 %) | 1.63 ms (−29 %) |
| The open day's panel under its strip | 1.84 ms (−22 %) | 1.87 ms (−19 %) |
| The legend | 2.00 ms (−15 %) | 1.95 ms (−15 %) |
| The header | 2.09 ms (−11 %) | 1.95 ms (−15 %) |
| The segments' nodes for screen readers | 2.28 ms (−3 %) | 1.93 ms (−16 %) |
| The hour axis | 2.34 ms (−1 %) | 2.22 ms (−3 %) |
| All the days | 0.54 ms (−77 %) | 0.47 ms (−80 %) |

The labels and totals are the largest part, but they have to stay. Only a cheaper layout of the
same labels could save some of their 29 %, and what is left of the frame is spread over every
other part of the list.

## With many more segments

| Pieces per segment | history-week | problem-periods | fragmented-day |
| --- | --- | --- | --- |
| 1 (15, 9 and 31 segments) | 2.83 ms | 3.12 ms | 2.64 ms |
| 4 (60, 36 and 124) | 3.70 ms | 5.10 ms | 3.66 ms |
| 16 (240, 144 and 496) | 7.48 ms | 12.84 ms | 8.85 ms |

From the first run. A segment adds 13 to 20 µs to a frame, and about 70 µs when it waits for an
answer: such a segment is a button of its own, which the keyboard can reach. A segment has a node
for screen readers and the keyboard, a piece of the open day's panel, and its painted quad. On
the CPU alone, a frame would pass 16.7 ms only with several hundred segments in the week, or
about 200 waiting for an answer. The busiest demo week holds 31 segments.

## Tried and dropped

- Making the layout cheaper by giving more containers a fixed size. The cost is spread over
  every row, so this means rewriting most of the week's layout, with a risk to the screenshots of
  every state, for part of the 29 % of the labels at best.

## Next lead

GPUI can reuse a view's last layout and paint while that view is not notified
(`AnyView::cached`). If each day were its own view, a frame that a hover or the open day's
popover asks for would lay out only the day that changed. With all the days left out, a frame
takes 0.5 ms, so a frame that changes one day would cost a fraction of today's 2.8 ms (inferred,
not measured). It has two costs. A cached view is laid out from the style it is given, not
measured from its content, so each day would need a fixed height. And the state of the week
would be split across views. The bench measures it only if it notifies one day's view instead of
redrawing the window, since a full redraw ignores the cache. It is worth doing only if frames of
the week show up as a problem on a slower machine.
