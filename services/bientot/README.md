# Bientôt service

The one web service of Bientôt, at `https://bientot.dev`. It shows the homepage,
counts the active installations without identifying anyone, and points installed copies at
their updates.

The service also answers at `https://worktime.thanaen.dev`, the site's first address. Installed
copies read their update feed and send their usage signal there (`FEED_URL` in
`crates/bientot-app/src/platform/direct.rs`, `ENDPOINT` in `crates/bientot-core/src/usage_ping.rs`),
and the usage signal follows no redirect. On that host, every route answers exactly as on
`bientot.dev`, except the HTML pages, `/`, `/en`, `/statistiques` and the two help pages, which
answer `301` to the same address on `bientot.dev` (`moved` in `src/site.ts`, decided by the `Host`
header). The app's two
addresses move to `bientot.dev` in a later release; the old host must keep serving until the
statistics show no older version.

| Route | Answer |
| --- | --- |
| `GET /` | The homepage, `site/index.html`; `301` to `bientot.dev` on the old host |
| `GET /en` | The homepage in English, `site/en.html`; `301` to `bientot.dev` on the old host |
| `GET /aide/afficher-l-icone`, `/en/help/show-the-icon` | The help page on showing the icon on a Linux desktop without a tray, `site/aide/afficher-l-icone.html` and `site/en/help/show-the-icon.html`; `301` to `bientot.dev` on the old host |
| `GET /statistiques` | The public statistics page, built from `site/statistiques.html`; `301` to `bientot.dev` on the old host |
| `GET /statistiques/<name>.<csv\|json>` | The open data files: `mensuel`, `quotidien`, `details` |
| `GET /fonts/<file>`, `/og/<page>.png`, `/screenshots/linux/<en\|fr>/<name>.png`, `/favicon.*`, `/apple-touch-icon.png`, `/analytics.js` | The files listed in `src/site.ts`; `404` for any other path |
| `GET /robots.txt`, `/sitemap.xml` | Generated from the pages listed in `src/site.ts` |
| `GET /plugins/revocations.json` | The signed plugin revocation list, `site/plugins/revocations.json` (see Plugin revocation list) |
| `POST /v1/ping` | `204`; `400` for any other shape, `413` above 256 bytes |
| `GET /updates/<file>` | `302` to that file in the GitHub Releases (see Updates); `404` for a name the Release workflow never publishes |
| `GET /download` | `302` to the Linux section of the homepage (`/#linux`, or `/en#linux` when the browser's first language is not French) for a Linux browser once Linux is launched and the latest release holds the Linux files (`linuxOffered` in `src/site.ts`); otherwise to the latest installer, as `/download/windows`. It answers with `Vary: user-agent, accept-language` |
| `GET /download/windows` | `302` to the latest installer, `Bientot-Setup.exe` (see Updates) |
| `GET /download/linux`, `/download/linux-arm64` | `302` to the latest AppImage of that architecture, `Bientot-x86_64.AppImage` or `Bientot-aarch64.AppImage` (see Updates) |

Every `GET` route also answers `HEAD`, with the same status and headers and no body.

## Pages

`site/index.html` is a static page in French, and `site/en.html` the same page in English, in the
app's WorkTime One theme. The two pages share their styles word for word (a test checks it), so a
change to one goes to the other. Each names the other with `hreflang` links (`TRANSLATIONS` in
`src/site.ts`, which pairs the help pages the same way), the English one also for readers of any
other language. The statistics page is
French only. It sets no
cookie: the fonts are subsets of the app's IBM Plex fonts (see Fonts below). Its
only scripts measure the audience and the loading speed with PostHog (see `docs/privacy.md`):
PostHog's library from `https://e.bientot.dev`, then `site/analytics.js`, which starts
it in cookieless mode with Web Vitals and nothing else (no autocapture, no session recording, no
surveys, no feature flags). `e.bientot.dev` is PostHog's managed reverse proxy for the
Bientôt project (a CNAME in the Vercel DNS of `bientot.dev`), so ad blockers that block PostHog's
own domains still let the page load. The older proxy `e.worktime.thanaen.dev` (a CNAME on
Cloudflare) still answers for pages cached before the switch.

`src/site.ts` lists the pages and the files they use. Each page has `<!-- head -->` in its
`<head>`; the service fills it with the title, description, canonical URL on `bientot.dev`, link-preview tags
(Open Graph, `summary_large_image`), icons, theme colours and the two analytics scripts, and adds the page to
`/sitemap.xml`. A new page or file must be listed there.

The help page « Afficher l’icône de Bientôt » and its English twin are the addresses the app
opens from the notice it shows on a Linux desktop without a tray (`shell::icon_help_url` in
`crates/bientot-app`), so they must not move. Until Bientôt for Linux is out, `LINUX_LAUNCHED` in
`src/site.ts` is false: the two pages answer, but carry `<meta name="robots" content="noindex">`,
stay out of `/sitemap.xml`, and no other page nor `llms.txt` links to them. Launch (T186 of
`specs/005-linux-support`) sets it to true and adds them to `llms.txt`.

The homepage's Linux downloads sit in `site/index.html` and `site/en.html` between
`<!-- linux:start -->` and `<!-- linux:end -->`: the hero buttons and note for a Linux visitor, the
« Aussi pour Linux » link, the `#linux` section and the script that marks a Linux or ARM visitor.
`withLinux` keeps them only while `linuxOffered` holds (the flag is set and the latest release holds
the Linux files) and drops them otherwise, so until the launch the pages are served as before. The
wording that names Windows alone (the eyebrow, some FAQ answers, the JSON-LD) sits between
`<!-- until-linux:start -->` and `<!-- until-linux:end -->`, which `withLinux` keeps only while Linux
is not offered, next to the Linux wording that replaces it. A page's `linux` field in `PAGES` gives
its title and meta description once Linux is offered.

Browsers keep a page five minutes (`Cache-Control: public, max-age=300`). Vercel's CDN keeps it as
long, then for 30 more days serves the copy it has at once while it asks the function for a fresh one
(`Vercel-CDN-Cache-Control: max-age=300, stale-while-revalidate=2592000`). The site has too few
visitors to keep the function warm, so without that a first visit waited for a cold start and
GitHub's answer before anything showed. Only the version note can be one visit late.

For search engines and AI assistants, the homepage also carries schema.org structured data (a
`SoftwareApplication` and its `SoftwareSourceCode`, in `site/index.html`), and `site/llms.txt`
summarises the app in English and French at `/llms.txt` ([llmstxt.org](https://llmstxt.org/)). Keep
both in step with the README when a feature changes. After a change to the pages reaches production,
tell IndexNow (Bing, and the assistants that search with it, such as DuckDuckGo's) to crawl them
again:

```sh
bun run scripts/indexnow.ts
```

Each page has a 1200 × 630 share image, drawn from an HTML source next to it. After changing
`site/og/home.html` or `site/og/home-en.html`, regenerate the PNG:

```sh
playwright screenshot --viewport-size=1200,630 "file://$PWD/site/og/home.html" site/og/home.png
playwright screenshot --viewport-size=1200,630 "file://$PWD/site/og/home-en.html" site/og/home-en.png
```

The screenshots of the Linux metainfo (`packaging/linux/dev.bientot.Bientot.metainfo.xml`), which
software centres show, live in `site/screenshots/linux/`. Every release's metainfo points at these
addresses, so a new rendering replaces a file under the same name. They are the `flatpak/` set of
the `GPUI screenshots` artifact, renamed: `flyout-frame-drawn.png` to `flyout.png`,
`week-history-week.png` to `week.png` and `week-range-work.png` to `week-correction.png`. A test
checks that each image the metainfo names is served at the size it states.

### Fonts

The pages use five faces of the app's IBM Plex fonts (`crates/bientot-app/assets/fonts`): Sans
400, 500 and 600, Mono 400 and 500. `scripts/fonts/subset.sh` cuts each face into two WOFF2 files
in `site/fonts`:

- a core file with printable ASCII, the no-break space, curly quotes, guillemets, en and em dashes,
  the ellipsis and every other character its family draws on the pages. Each page preloads the
  core files of the faces it uses.
- an extended file with the rest of Latin-1 and Latin Extended-A. Its `unicode-range` keeps it from
  downloading until a page draws one of its characters; no page does today.

Each file keeps the source's outlines, metrics and TrueType hinting, and only the OpenType features
its text uses (`kern`, and `liga` for « fi »). Plex is a Reserved Font Name under the OFL
(`site/fonts/OFL.txt`), so the subsets are named Bientot Sans and Bientot Mono inside the files. The
file names carry a hash of their content, so the service lets browsers keep them for a year.

The script renders every page and state with the service's code (`scripts/fonts/pages.ts`), reads in
Chromium which characters each face draws (`scripts/fonts/browse.ts`), then writes the fonts, their
`@font-face` rules and preloads in `site/index.html`, `site/statistiques.html` and
`site/og/home.html`, and `src/fonts.ts`. It is not part of the build: run it by hand and commit what
it writes.

Until a Sans file arrives, the pages draw its text with `Bientot Sans Fallback`: Arial (Liberation
Sans or Arimo on Linux) scaled with `size-adjust` and the metric overrides so that the site's text
is as wide and as tall as in Plex, so lines break in the same places and nothing moves when Plex
arrives (`docs/perf/site.md`). The script computes the scale from the text each face draws and
writes these rules too; it reads Arial's metrics from Liberation Sans, found with `fc-match`.
`scripts/perf/layout-shift.ts` measures how far the pages move while their fonts load.

The script needs bun, python3, Liberation Sans (`fonts-liberation` on Debian and Ubuntu) and, once
per checkout:

```sh
bun add --no-save playwright && bunx playwright install chromium
pip install fonttools brotli numpy pillow
```

```sh
./scripts/fonts/subset.sh
```

Run it again after a change that adds characters to the pages or the statistics, changes a
`font-weight`, `font-family`, `text-overflow` or `hyphens`, or adds a face. Until then, a new
character outside the core files still shows in Plex, from the extended file, a moment later;
one outside Latin-1 and Latin Extended-A shows in the fallback font.

To check that a change leaves the pages looking the same, render the pages of both versions and
compare their screenshots (`--hinting full` applies the fonts' hinting, as Windows does):

```sh
git worktree add /tmp/before main
bun scripts/fonts/pages.ts /tmp/before/services/bientot /tmp/pages-before
bun scripts/fonts/browse.ts /tmp/pages-before /tmp/before/services/bientot /tmp/before.json --shots /tmp/shots-before --hinting full
bun scripts/fonts/pages.ts /tmp/pages-after
bun scripts/fonts/browse.ts /tmp/pages-after . /tmp/after.json --shots /tmp/shots-after --hinting full
python3 scripts/fonts/diff.py /tmp/shots-before /tmp/shots-after /tmp/shots-diff
```

The reports list the font files each page downloads and preloads. `specimen.html` is not a page of
the site: it shows text the pages do not use today (italics, other Latin letters, CJK).

## Usage signal

Once a day, Bientôt sends:

```json
{"version":"1.0.0","channel":"store","first_this_month":false}
```

`channel` is `store`, `direct` (installed by `Setup.exe`), `zip`, `flatpak` or `appimage`. Linux
builds (`flatpak`, `appimage`) may add two fields, both or neither, from closed lists:

```json
{"version":"1.0.0","channel":"flatpak","first_this_month":false,"desktop":"gnome","session":"wayland"}
```

`desktop` is `gnome`, `kde`, `cinnamon`, `xfce` or `other`, and `session` is `wayland` or `x11`
(`src/ping.ts`). Any other shape, value or key set answers `400`, and so do these two fields with a
Windows channel. The service checks the shape, then sends the signal to the WorkTime project in
PostHog EU as a `usage_ping` event (`src/store.ts`): the fields it received, a random id used once, no person profile
(`$process_person_profile: false`), no IP address and no GeoIP lookup, and the UTC day's midnight
as its time, so that the signals of one day cannot be told apart. The project also discards IP
addresses. The service stores nothing and logs nothing. When PostHog refuses the event, the
service answers `500` and the app tries again within the hour.

## Statistics

`/statistiques` publishes what the counters allow, as a page and as CSV and JSON files under CC0.
`src/stats.ts` holds the publication rules, tested in `stats.test.ts`:

- only finished UTC days: the current day appears the next day;
- monthly figures only for finished months, so that two snapshots of a growing total never show
  what one day added;
- no figure under 10: the cell is empty (`null`), or the key joins `autres`. While `autres` is
  under 10, the smallest shown key joins it too, so that no hidden figure can be found by
  subtracting the shown ones from the month's exact total;
- the version, channel, desktop and session figures are rounded to the nearest 5; the desktop and
  session figures count Linux installations only, since Windows sends neither;
- a month's daily average and peak come from the published days, a hidden day counting as 0;
- a month whose actives exceed the total of its published days stays hidden: every first-of-month
  signal is also a day's signal, so the excess would tell what the hidden days hold;
- the last 12 finished months.

The figures come from the `usage_daily` endpoint of the PostHog project, a saved SQL query
pinned to its version in `src/store.ts` (`ENDPOINT`, version 2). It answers one row per UTC day,
version, channel, desktop and session over the last 400 days (the desktop and the session are empty
for a Windows signal): the signals, and the first-of-month signals among them. The
service asks for a fresh answer (`refresh: "force"`), since a cached one could predate the end of
the day it publishes; it does so once per finished day and instance. The service calls it with a
project secret API key limited to `endpoint:read`, `POSTHOG_PERSONAL_API_KEY`; without it, the page and the files answer `500`.

```sql
SELECT
  toString(toDate(timestamp)) AS day,
  toString(properties.version) AS version,
  toString(properties.channel) AS channel,
  coalesce(toString(properties.desktop), '') AS desktop,
  coalesce(toString(properties.session), '') AS session,
  count() AS pings,
  countIf(properties.first_this_month = true) AS first_of_month
FROM events
WHERE event = 'usage_ping'
  AND timestamp >= now() - INTERVAL 400 DAY
GROUP BY day, version, channel, desktop, session
ORDER BY day, version, channel, desktop, session
LIMIT 10000
```

The figures change once a day, so they cost almost nothing to serve. On a cache miss the function
calls the endpoint once and keeps the result in memory until the day changes. Each answer carries `Cache-Control: public, max-age=600` for browsers,
`Vercel-CDN-Cache-Control` up to 00:05 UTC the next day with an hour of `stale-while-revalidate`,
and an `ETag` named after the last day it covers. The page is drawn on the server as HTML and CSS,
with no script.

## Updates

The Release workflow (`.github/workflows/release.yml`) publishes each release as a GitHub Release
named `v<version>`: the installer, the portable ZIP, the packages and the `releases.win.json`
feed, which lists every package. vpk names the files after the packId, `Thanaen.WorkTime`, which
installed copies update by: `Thanaen.WorkTime-win-Setup.exe`, `Thanaen.WorkTime-win-Portable.zip`
and `Thanaen.WorkTime-<version>-full.nupkg` or `-delta.nupkg`. The workflow also publishes the
installer and the ZIP as `Bientot-Setup.exe` and `Bientot-Portable.zip`. A release that carries
Linux files adds, for each architecture, a feed (`releases.linux.json`, `releases.linux-arm64.json`),
packages that name the channel after the version (`Thanaen.WorkTime-<version>-linux-full.nupkg`,
`…-linux-arm64-delta.nupkg`), and the AppImage under the app's name (`Bientot-x86_64.AppImage`,
`Bientot-aarch64.AppImage`). The app reads `https://worktime.thanaen.dev/updates/releases.<channel>.json`
with no query string and no identifier. The service redirects, without caching:

- the feeds, the installer, the portable ZIP and the AppImages to the latest release's copy;
- a package to the release of its version;
- `/download/windows` to `Bientot-Setup.exe`, and `/download/linux` and `/download/linux-arm64` to
  the AppImage of that architecture. `/download` sends a Linux browser to the page's Linux section
  once Linux is launched, and anyone else to `Bientot-Setup.exe`.

vpk also writes `assets.<channel>.json` and `RELEASES-<channel>`, which the app does not read, so
the service does not serve them.

These addresses stay the same wherever the files live.

## Plugin revocation list

`site/plugins/revocations.json` is the list of plugins and signing keys the app turns off from a
distance (`specs/003-plugin-runtime/contracts/revocations.md`). The app checks its signature with the
public key built into it and ignores a list that is older than the last one it kept or past its
`expires` date, so the file is never edited here: the maintainer edits it on the machine that holds
the offline key, increments `version`, signs it with
`bientot-plugin sign-revocations revocations.json --key <key file>` (`docs/code-signing.md`), and the
signed file replaces this one in a `site` pull request. Browsers and the CDN keep it one hour.

A test checks the signature and fails once the list expires within 30 days, so a new one is signed
before installed copies stop taking it.

## Run

```sh
bun install
bun test
bun run dev        # http://localhost:3000, signals kept in memory
```

## Deploy

Vercel project `worktime`, root directory `services/bientot`, Bun runtime (`vercel.json`),
function region `dub1` (a project setting), domains `bientot.dev` (with `www.bientot.dev`
redirecting to it) and `worktime.thanaen.dev`. Variable:
`POSTHOG_PERSONAL_API_KEY` (above). The PostHog project token and id are in `server.ts`: the token only
lets one send events. Outside Vercel, the signals stay in memory.

The packages are unsigned, so whoever can publish a release chooses what every installed copy
runs at its next start: only the Release workflow's publish job can write to the repository's
releases.

The project is connected to GitHub, with `main` as the production branch: a push to `main`
deploys to production, and a push to another branch builds a preview. The `ignoreCommand` in
`vercel.json` skips a commit when nothing in this folder changed since the branch's last
deployment, so a push that only touches files outside this folder neither builds nor turns a
pull request red. On a branch's first deployment there is no previous deployment, so it
compares with the parent commit. When that commit is gone, after a squash merge or a force
push, it builds instead of failing.
Builds run on Vercel and use no GitHub Actions minutes.

To redeploy without a commit, run `vercel deploy --prod` from the repository root.
