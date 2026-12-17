# The bientot.dev site: loading and layout shifts

Measured on 2026-12-11 (issue #339). The site is the Bun service in `services/bientot`, served by
Vercel behind its CDN.

## What was measured

**Field data.** PostHog collects web vitals from real visits (`$web_vitals`, see
`services/bientot/site/analytics.js`). Over 30 days, `/` had 26 samples, from about fifteen
visits. That is too few for a stable 75th percentile, so the numbers below are only a direction:

| Metric, `/`, 30 days | 75th percentile | Good below |
| --- | --- | --- |
| Largest contentful paint | 3.1 s | 2.5 s |
| First contentful paint | 2.3 s | 1.8 s |
| Cumulative layout shift | 0.118 | 0.1 |

The paint times come from a handful of slow visits (one at 9.3 s, one at 5.5 s, the rest under
2.4 s). The layout shift is steadier: four visits in November moved by 0.07 to 0.12, the largest
on Windows. These samples carry no attribution, so the lab bench below finds where the page moves.

**Server.** `curl` from the cloud container, through its proxy, on 2026-12-11 (time to the first
byte, three requests each):

| Request | Time to first byte |
| --- | --- |
| Page in the CDN (`x-vercel-cache: HIT`) | 0.15 to 0.25 s |
| Page not in the CDN, function warm (`?bench=<random>`) | 0.20 to 0.47 s |
| Page not in the CDN, function cold (first request of the morning) | 1.9 s |

Most of a HIT is the path from the container to the CDN. Since PR #145 a page is served from
the CDN, even stale, except the first request at an edge after a deployment or after the CDN
dropped its copy. That first request waits for a cold function. With about fifteen visits a
month, nothing in the service can keep a function warm for them, so this part stays as it is.

**Lab bench.** `services/bientot/scripts/perf/layout-shift.ts` renders every page with the
service's code (`scripts/fonts/pages.ts`), opens it in Chromium with the font files held back
400 ms, so the first paint uses the fallback fonts as on a first visit, and sums the layout
shifts per viewport. Three runs per page and viewport give the same value to four decimals.

The bench runs Chromium on Linux, so its fallbacks are Linux fonts: before the change, the
container's `system-ui` (Inter here, since Segoe UI is missing); after it, Liberation Sans scaled
to Plex. The viewport sizes stand for phones and laptops; the fonts do not. Windows draws the
"before" text with Segoe UI, whose widths differ from Inter's, which is why the field shifts are
largest there.

## What limits it

The pages paint before their fonts arrive (`font-display: swap`): the first paint comes about
150 ms after the HTML instead of a round trip later. Until IBM Plex arrives, the text is drawn
with the next font of the stack, Segoe UI on Windows and the system font elsewhere. Those fonts
are wider or narrower than Plex, so lines break in other places. When Plex arrives the lines
break again, and everything below them moves.

On the French homepage the hero's two buttons fit on one row with Plex and wrap onto two rows
with the fallback, so the whole page moves up 52 px at 1366 px and wider. On a phone the hero's
text wraps differently and moves the buttons by 28 px. On the other pages, one paragraph
wrapping differently moves the main column by 28 px on a phone.

## The change

`scripts/fonts/subset.py` now writes a second family, `Bientot Sans Fallback`, next to the Plex
rules of each served page. Its faces are Arial (Liberation Sans or Arimo on Linux, which share
Arial's metrics), scaled with `size-adjust` so that the text the site draws in each Sans weight
is as wide in Arial as in Plex, with `ascent-override` and `descent-override` set to Plex's
heights. The stack becomes `"IBM Plex Sans", "Bientot Sans Fallback", "Segoe UI", system-ui,
sans-serif`. A fallback face covers only the characters the Plex files hold, so a character Plex
lacks is still drawn by Segoe UI or the system font, as before.

Once Plex has loaded, the fallback draws nothing. Screenshots of every page and state, light and
dark, phone and desktop (`browse.ts --shots`, `diff.py`), are identical before and after: 88 of
88. The pages download and preload the same font files.

| Page | Viewport | CLS before | CLS after |
| --- | --- | --- | --- |
| Homepage (French) | phone 375 px | 0.1384 | 0.0005 |
| Homepage (French) | laptop 1366 px | 0.0980 | 0.0837 |
| Homepage (French) | desktop 1920 px | 0.0813 | 0.0762 |
| Homepage (English) | phone, laptop, desktop | 0.0003 to 0.0009 | 0.0000 to 0.0004 |
| Statistics | phone | 0.0170 | 0.0000 |
| Help pages (French, English) | phone | 0.0181, 0.0216 | 0.0000 |
| Statistics, help pages | laptop, desktop | 0.0001 to 0.0016 | 0.0000 |

In the bench, the worst page and viewport goes from 0.138 to 0.084 (−39 %), and at 375 px every
page stops moving. The first paint does not change (136 to 160 ms in the bench).

Where it applies: the fallback needs Arial or a font with its metrics. Windows and macOS (iOS
included) have Arial, and most Linux desktops have Liberation Sans. Android has none of them, so
an Android phone still draws the waiting text with Roboto, unscaled, as before. Browsers that do
not support the metric overrides still apply the width scale, which is what decides where lines
break.

`services/bientot/app.test.ts` checks that every served page declares a fallback face for each
Sans weight it declares, and that its stack lists the fallback right after Plex.

## The hero buttons (#340)

On the French homepage at 1366 px and wider, the two hero buttons fitted on one row with Plex
with 0.2 px to spare (503.2 px in a 503.4 px column). Scaled Arial is 1.5 px wider on that text,
so the row still wrapped until Plex arrived, and a system that rounds text widths differently
could wrap it for good. No fallback can match every line to a fraction of a pixel (the scale
also ignores Plex's kerning), so the row needed slack.

The review panel compared a smaller gap between the buttons (4 px of slack), a wider text column
(37 px, but the intro text and the app picture move) and less padding in the hero buttons. It
chose `.cta .btn { padding: 0 14px; }`: the buttons are 4 px narrower, nothing else moves, and
the row keeps 8.2 px of slack with Plex and 6.7 px with the fallback. The labels stay: « Programme
d’installation » is the term the note under the button and the FAQ use. On a phone the buttons
already take the full width, so nothing changes there.

| Page | Viewport | CLS after the fallback | CLS after the padding |
| --- | --- | --- | --- |
| Homepage (French) | laptop 1366 px | 0.0837 | 0.0001 |
| Homepage (French) | desktop 1920 px | 0.0762 | 0.0000 |

Every page and viewport of the bench is now under 0.001.

## Tried and dropped

- `font-display: optional` would stop every shift, but most visits are first visits, and they
  would mostly see Arial instead of Plex.
- `font-display: block` would hide the text until the fonts arrive, a round trip later on a
  first visit, which delays the first paint.
- A per-line scale is impossible: one `size-adjust` applies to the whole face.

## The statistics page and the usage signal (2026-12-17)

Measured with `curl` from the cloud container, through its proxy (issue #366). Time to the first
byte:

| Request | Time to first byte |
| --- | --- |
| `/statistiques`, page in the CDN (`x-vercel-cache: HIT`) | 0.14 to 0.20 s |
| `/statistiques?bench=<random>`, function warm | 0.20 to 0.24 s (4 of 5) |
| `/statistiques?bench=<random>`, a new function instance | 1.39 s (1 of 5) |
| `/statistiques/quotidien.json`, `/statistiques/details.csv`, in the CDN | 0.12 to 0.19 s |
| `POST /v1/ping` with an empty object, answered 400 | 0.19 to 0.25 s |

The page is 6.6 KB compressed and draws its figures on the server, so it needs no script to show
them, and the lab bench above already finds no layout shift on it (under 0.001 at every
viewport).

A HIT costs the same as the homepage: most of it is the path from the container to the CDN. A
miss on a warm function adds about 60 ms. The slow miss is a function that starts and asks
PostHog for the totals: each instance computes the figures once per UTC day and keeps them, and
the CDN keeps each answer until 00:05 UTC the next day, so a visitor waits for PostHog only on
the first request at an edge after that. As on the homepage, there are too few visits for
anything in the service to keep a function warm for them.

The signal endpoint was timed with a body it refuses, so that the bench records no signal. A
valid signal also waits for PostHog to accept the event (5 s at most) before it answers. The app
sends it at most once a day from a background thread, and nothing in the app waits on the
answer, so its time does not reach the user.

Nothing here can gain 20 %: the code stays as it is.

## Run it again

From `services/bientot`, after the one-time setup of the Fonts section of its README:

```sh
bun scripts/perf/layout-shift.ts            # --font-delay <ms>, --runs <n>
```

The server times come from `curl -s -o /dev/null -w '%{time_starttransfer}\n' <url>`, three to
five requests each; add `?bench=$RANDOM` to a page to skip the CDN.

The field figures come from PostHog project « Bientôt »: the `$web_vitals` events with
`$host = 'bientot.dev'`, 75th percentile of `$web_vitals_CLS_value`, `$web_vitals_LCP_value` and
`$web_vitals_FCP_value` over 30 days.
