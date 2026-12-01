import { MAX_BODY_BYTES, parsePing, utcDay } from "./ping";
import { APPIMAGES, SETUP, latestVersion, redirect, releaseUrl } from "./releases";
import { LINUX_LAUNCHED, homeFor, linuxOffered, moved, runsLinux, siteRoutes } from "./site";
import { DATASETS, type Dataset, type PublicStats, firstDay, lastFinishedDay, publish, toCsv } from "./stats";
import { renderPage } from "./stats-page";
import type { UsageStore } from "./store";

export interface AppOptions {
  store: UsageStore;
  now?: () => Date;
  // The latest release's version, or null when it cannot be known.
  latest?: () => Promise<string | null>;
  // Whether Bientôt for Linux is out; LINUX_LAUNCHED unless a test says otherwise.
  linuxLaunched?: boolean;
}

// Nothing here logs the request, its body or the caller's address.
export function createApp({ store, now = () => new Date(), latest = latestVersion, linuxLaunched = LINUX_LAUNCHED }: AppOptions) {
  // The Release workflow publishes at most a few times a day: a warm function asks GitHub again
  // after ten minutes, or after one when GitHub did not answer. Once a version is known, pages show
  // it at once while the next answer is awaited, and keep it when GitHub does not answer.
  let version: { until: number; value: Promise<string | null> } | undefined;
  let known: string | null = null;
  const latestRelease = () => {
    const time = now().getTime();
    if (!version || time >= version.until) {
      const value: Promise<string | null> = latest().then((found) => {
        if (found) known = found;
        else if (version?.value === value) version.until = time + 60_000;
        return known;
      });
      version = { until: time + 600_000, value };
    }
    return known ? Promise.resolve(known) : version.value;
  };

  // The public figures only change when a UTC day ends: a warm function computes them once per day,
  // and the CDN keeps each answer until the next day (statsHeaders), so PostHog is rarely asked.
  let cached: { through: string; stats: Promise<PublicStats> } | undefined;
  const publicStats = () => {
    const through = lastFinishedDay(now());
    if (cached?.through !== through) {
      const stats = store.totals(firstDay(through), through).then(({ days, cells }) => publish(days, cells, through));
      stats.catch(() => (cached = undefined));
      cached = { through, stats };
    }
    return cached.stats;
  };
  const statsResponse = async (request: Request, name: string, type: string, body: (stats: PublicStats) => string | Promise<string>) => {
    const stats = await publicStats();
    const headers = statsHeaders(now(), `"${name}-${stats.through}"`, type);
    // Vercel compresses the answer and turns the ETag into a weak one (W/"…"), which browsers send back.
    const known = (request.headers.get("if-none-match") ?? "").split(",").map((tag) => tag.trim().replace(/^W\//, ""));
    if (known.includes(headers.etag)) return new Response(null, { status: 304, headers });
    return new Response(await body(stats), { headers });
  };

  return withHead({
    ...siteRoutes(latestRelease, linuxLaunched),
    "/v1/ping": {
      async POST(request: Request): Promise<Response> {
        const text = await request.text();
        if (new TextEncoder().encode(text).length > MAX_BODY_BYTES) return new Response(null, { status: 413 });

        let body: unknown;
        try {
          body = JSON.parse(text);
        } catch {
          return new Response(null, { status: 400 });
        }
        const ping = parsePing(body);
        if (!ping) return new Response(null, { status: 400 });

        await store.record(ping, utcDay(now()));
        return new Response(null, { status: 204 });
      },
    },
    "/statistiques": {
      GET(request: Request): Response | Promise<Response> {
        return moved(request) ?? statsResponse(request, "page", "text/html; charset=utf-8", renderPage);
      },
    },
    "/statistiques/:file": {
      async GET(request: Request & { params: { file: string } }): Promise<Response> {
        const match = /^(mensuel|quotidien|details)\.(csv|json)$/.exec(request.params.file);
        if (!match) return new Response(null, { status: 404 });
        const dataset = DATASETS[match[1] as Dataset];
        const csv = match[2] === "csv";
        const response = await statsResponse(
          request,
          request.params.file,
          csv ? "text/csv; charset=utf-8" : "application/json",
          (stats) => (csv ? toCsv(dataset.columns, dataset.rows(stats)) : JSON.stringify(dataset.rows(stats))),
        );
        // Open data: scripts on other sites may read the files.
        response.headers.set("access-control-allow-origin", "*");
        return response;
      },
    },
    "/updates/:file": {
      GET(request: Request & { params: { file: string } }): Response {
        return redirect(releaseUrl(request.params.file));
      },
    },
    // The address to give anyone: the Linux section of the page in the visitor's language when they
    // run Linux and the site offers it, the Windows installer otherwise. The answer depends on both
    // headers, and nothing keeps it.
    "/download": {
      async GET(request: Request): Promise<Response> {
        const linux = runsLinux(request.headers.get("user-agent")) && linuxOffered(linuxLaunched, await latestRelease());
        const location = linux ? `${homeFor(request.headers.get("accept-language"))}#linux` : releaseUrl(SETUP);
        const response = redirect(location);
        response.headers.set("vary", "user-agent, accept-language");
        return response;
      },
    },
    "/download/windows": {
      GET(): Response {
        return redirect(releaseUrl(SETUP));
      },
    },
    "/download/linux": {
      GET(): Response {
        return redirect(releaseUrl(APPIMAGES.linux));
      },
    },
    "/download/linux-arm64": {
      GET(): Response {
        return redirect(releaseUrl(APPIMAGES["linux-arm64"]));
      },
    },
  });
}

type Handler = (request: Request & { params: Record<string, string> }) => Response | Promise<Response>;

// A HEAD for every GET: the same status and headers, without the body. Bun.serve answers HEAD from
// GET by itself, but not on Vercel, where a HEAD fell through to the 404 of server.ts, and crawlers
// and link checkers ask with HEAD whether a page exists.
function withHead<T extends Record<string, object>>(routes: T): T {
  for (const route of Object.values(routes) as { GET?: Handler; HEAD?: Handler }[]) {
    const get = route.GET;
    if (!get) continue;
    route.HEAD = async (request) => {
      const { status, headers } = await get(request);
      return new Response(null, { status, headers });
    };
  }
  return routes;
}

// Browsers keep an answer ten minutes; Vercel's CDN keeps it until five minutes past the next UTC
// midnight, then serves it for one more hour while it fetches the new day's figures.
function statsHeaders(now: Date, etag: string, type: string): Record<string, string> & { etag: string } {
  const refresh = Date.UTC(now.getUTCFullYear(), now.getUTCMonth(), now.getUTCDate() + 1, 0, 5);
  const seconds = Math.max(60, Math.round((refresh - now.getTime()) / 1000));
  return {
    "content-type": type,
    "cache-control": "public, max-age=600",
    "vercel-cdn-cache-control": `max-age=${seconds}, stale-while-revalidate=3600`,
    etag,
  };
}
