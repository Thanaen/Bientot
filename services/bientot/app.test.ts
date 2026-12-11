import { afterEach, beforeEach, describe, expect, test } from "bun:test";
import { createPublicKey, verify } from "node:crypto";
import { createApp } from "./src/app";
import { FONTS } from "./src/fonts";
import { FIRST_LINUX_RELEASE, holdsLinuxFiles } from "./src/releases";
import { INDEXNOW_KEY, LINUX_LAUNCHED } from "./src/site";
import { MemoryStore } from "./src/store";

let clock: Date;
let app: ReturnType<typeof createApp>;

beforeEach(() => {
  clock = new Date("2026-10-12T22:30:00Z");
  app = createApp({ store: new MemoryStore(), now: () => clock, latest: async () => "0.2.0-alpha.53" });
});

const ping = (body: unknown) =>
  app["/v1/ping"].POST(
    new Request("http://local/v1/ping", { method: "POST", body: typeof body === "string" ? body : JSON.stringify(body) }),
  );
describe("POST /v1/ping", () => {
  test.each(["store", "direct", "zip", "flatpak", "appimage"])("accepts the signal of the %s channel", async (channel) => {
    const response = await ping({ version: "1.0.0", channel, first_this_month: true });
    expect(response.status).toBe(204);
  });

  test("accepts a direct release numbered by main's commit count", async () => {
    const response = await ping({ version: "1.0.1234", channel: "direct", first_this_month: false });
    expect(response.status).toBe(204);
  });

  test.each(["flatpak", "appimage"])("accepts the desktop and session of the %s channel", async (channel) => {
    const response = await ping({ version: "1.0.0", channel, first_this_month: true, desktop: "gnome", session: "wayland" });
    expect(response.status).toBe(204);
  });

  test("accepts the longest Linux signal under the size limit", async () => {
    const body = JSON.stringify({
      version: "123.123.12345-" + "a".repeat(20),
      channel: "appimage",
      first_this_month: false,
      desktop: "cinnamon",
      session: "wayland",
    });
    expect(body.length).toBeLessThan(256);
    expect((await ping(body)).status).toBe(204);
  });

  test.each([
    ["the Linux fields with a Windows channel", { version: "1.0.0", channel: "direct", first_this_month: true, desktop: "gnome", session: "x11" }],
    ["a desktop outside the list", { version: "1.0.0", channel: "flatpak", first_this_month: true, desktop: "Hyprland", session: "wayland" }],
    ["a session outside the list", { version: "1.0.0", channel: "flatpak", first_this_month: true, desktop: "kde", session: "mir" }],
    ["a desktop without a session", { version: "1.0.0", channel: "appimage", first_this_month: true, desktop: "kde" }],
    ["a session without a desktop", { version: "1.0.0", channel: "appimage", first_this_month: true, session: "x11" }],
    ["a patch number of six digits", { version: "1.0.123456", channel: "direct", first_this_month: true }],
    ["an extra field", { version: "1.0.0", channel: "store", first_this_month: true, id: "abc" }],
    ["a missing field", { version: "1.0.0", channel: "store" }],
    ["free text as version", { version: "hello world", channel: "store", first_this_month: true }],
    ["an unknown channel", { version: "1.0.0", channel: "steam", first_this_month: true }],
    ["a string flag", { version: "1.0.0", channel: "zip", first_this_month: "yes" }],
    ["an array", [1, 2, 3]],
    ["invalid JSON", "{"],
  ])("rejects %s", async (_, body) => {
    expect((await ping(body)).status).toBe(400);
  });

  test("rejects an oversized body", async () => {
    expect((await ping("x".repeat(300))).status).toBe(413);
  });
});

describe("GET /updates/:file", () => {
  const get = (file: string) =>
    app["/updates/:file"].GET(Object.assign(new Request(`http://local/updates/${file}`), { params: { file } }));
  const releases = "https://github.com/Thanaen/Bientot/releases";

  test("points at the latest release's feed, uncached", () => {
    const response = get("releases.win.json");
    expect(response.status).toBe(302);
    expect(response.headers.get("location")).toBe(`${releases}/latest/download/releases.win.json`);
    expect(response.headers.get("cache-control")).toBe("no-store");
  });

  test.each(["full", "delta"])("points at a %s package in the release of its version", (kind) => {
    const file = `Thanaen.WorkTime-0.2.0-alpha.13-${kind}.nupkg`;
    expect(get(file).headers.get("location")).toBe(`${releases}/download/v0.2.0-alpha.13/${file}`);
  });

  test.each([
    ["1.0.150-linux-full", "1.0.150"],
    ["1.0.150-linux-delta", "1.0.150"],
    ["1.0.150-linux-arm64-full", "1.0.150"],
    ["1.0.150-linux-arm64-delta", "1.0.150"],
    ["0.2.0-alpha.13-linux-full", "0.2.0-alpha.13"],
  ])("points at the Linux package %s in the release of its version", (name, version) => {
    const file = `Thanaen.WorkTime-${name}.nupkg`;
    expect(get(file).headers.get("location")).toBe(`${releases}/download/v${version}/${file}`);
  });

  test.each(["releases.linux.json", "releases.linux-arm64.json"])("points at the latest release's feed %s", (file) => {
    expect(get(file).headers.get("location")).toBe(`${releases}/latest/download/${file}`);
  });

  test.each([
    "..",
    ".hidden",
    "a/b",
    "a%2Fb",
    "",
    "RELEASES",
    "RELEASES-linux",
    "assets.linux.json",
    "Thanaen.WorkTime-x-full.nupkg",
    "Thanaen.WorkTime-1.0.150-linux-x64-full.nupkg",
    "Other-1.0.0-full.nupkg",
  ])(
    "finds no file named %p",
    (file) => {
      expect(get(file).status).toBe(404);
    },
  );

  test.each([
    "Thanaen.WorkTime-win-Setup.exe",
    "Thanaen.WorkTime-win-Portable.zip",
    "Bientot-Setup.exe",
    "Bientot-Portable.zip",
    "Bientot-x86_64.AppImage",
    "Bientot-aarch64.AppImage",
  ])(
    "points at the latest release's %s",
    (file) => {
      expect(get(file).headers.get("location")).toBe(`${releases}/latest/download/${file}`);
    },
  );

  test("/download/windows points at the latest installer under the app's name", () => {
    const response = app["/download/windows"].GET();
    expect(response.status).toBe(302);
    expect(response.headers.get("location")).toBe(`${releases}/latest/download/Bientot-Setup.exe`);
    expect(response.headers.get("cache-control")).toBe("no-store");
  });

  test.each([
    ["/download/linux", "Bientot-x86_64.AppImage"],
    ["/download/linux-arm64", "Bientot-aarch64.AppImage"],
  ] as const)("%s points at the latest AppImage of that architecture", (path, file) => {
    const response = app[path].GET();
    expect(response.status).toBe(302);
    expect(response.headers.get("location")).toBe(`${releases}/latest/download/${file}`);
    expect(response.headers.get("cache-control")).toBe("no-store");
  });
});

describe("/download", () => {
  const releases = "https://github.com/Thanaen/Bientot/releases/latest/download";
  const setup = `${releases}/Bientot-Setup.exe`;
  const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0";
  const FIREFOX_LINUX = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";
  const UBUNTU = "Mozilla/5.0 (X11; Ubuntu; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";
  const ARM = "Mozilla/5.0 (X11; Linux aarch64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
  const ANDROID = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
  const CHROMEOS = "Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
  const MAC = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15";

  let asked: number;
  const download = (options: { launched: boolean; version?: string | null }, headers: Record<string, string> = {}) => {
    asked = 0;
    const site = createApp({
      store: new MemoryStore(),
      linuxLaunched: options.launched,
      latest: async () => {
        asked++;
        return options.version === undefined ? FIRST_LINUX_RELEASE : options.version;
      },
    });
    return site["/download"].GET(new Request("http://local/download", { headers }));
  };

  test.each([WINDOWS, FIREFOX_LINUX, ANDROID, MAC])("until Linux is out, sends %p to the installer", async (agent) => {
    const response = await download({ launched: LINUX_LAUNCHED }, { "user-agent": agent });
    expect(response.status).toBe(302);
    expect(response.headers.get("location")).toBe(setup);
    expect(response.headers.get("cache-control")).toBe("no-store");
    expect(response.headers.get("vary")).toBe("user-agent, accept-language");
  });

  test.each([
    [FIREFOX_LINUX, "fr-FR,fr;q=0.8,en-US;q=0.5", "/#linux"],
    [UBUNTU, "en-US,en;q=0.5", "/en#linux"],
    [ARM, "de-DE,de;q=0.9", "/en#linux"],
    [FIREFOX_LINUX, "FR", "/#linux"],
    [FIREFOX_LINUX, "*", "/#linux"],
  ])("once Linux is out, sends %p with Accept-Language %p to %p", async (agent, language, location) => {
    const response = await download({ launched: true }, { "user-agent": agent, "accept-language": language });
    expect(response.status).toBe(302);
    expect(response.headers.get("location")).toBe(location);
    expect(response.headers.get("cache-control")).toBe("no-store");
    expect(response.headers.get("vary")).toBe("user-agent, accept-language");
  });

  test("once Linux is out, a Linux browser that names no language gets the French page", async () => {
    const response = await download({ launched: true }, { "user-agent": FIREFOX_LINUX });
    expect(response.headers.get("location")).toBe("/#linux");
  });

  test.each([WINDOWS, ANDROID, CHROMEOS, MAC])("once Linux is out, still sends %p to the installer without asking GitHub", async (agent) => {
    const response = await download({ launched: true }, { "user-agent": agent, "accept-language": "fr-FR" });
    expect(response.headers.get("location")).toBe(setup);
    expect(asked).toBe(0);
  });

  test("a request with no User-Agent gets the installer", async () => {
    const response = await download({ launched: true });
    expect(response.headers.get("location")).toBe(setup);
  });

  test("once Linux is out, a latest release without the Linux files sends Linux to the installer", async () => {
    const response = await download({ launched: true, version: "1.0.208" }, { "user-agent": FIREFOX_LINUX });
    expect(response.headers.get("location")).toBe(setup);
  });

  test("once Linux is out, an unknown latest release still sends Linux to its section", async () => {
    const response = await download({ launched: true, version: null }, { "user-agent": FIREFOX_LINUX });
    expect(response.headers.get("location")).toBe("/#linux");
  });

  test.each([
    ["/", "fr", "Aussi pour Linux", "/aide/afficher-l-icone"],
    ["/en", "en", "Also for Linux", "/en/help/show-the-icon"],
  ])("once Linux is out, %p holds the Linux section that /download sends to", async (path, language, link, help) => {
    const site = createApp({ store: new MemoryStore(), linuxLaunched: true, latest: async () => FIRST_LINUX_RELEASE });
    const routes: Record<string, unknown> = site;
    const page = await (await (routes[path] as { GET(r: Request): Promise<Response> }).GET(new Request(`http://local${path}`))).text();
    const target = (await download({ launched: true }, { "user-agent": FIREFOX_LINUX, "accept-language": language })).headers.get("location")!;
    expect(target).toBe(`${path}#linux`);
    expect(page).toContain('<section class="dl-linux" id="linux" aria-labelledby="linux-title">');
    expect(page).toContain('href="https://flathub.org/apps/dev.bientot.Bientot"');
    expect(page).toContain('href="/download/linux"');
    expect(page).toContain('href="/download/linux-arm64"');
    expect(page).toContain(`<a class="nb" href="#linux">${link}</a>`);
    expect(page).toContain(`href="${help}"`);
    expect(page).toContain('h.classList.add("linux")');
    expect(page).not.toContain("<!-- ");
  });

  test.each([
    ["until Linux is out", false, FIRST_LINUX_RELEASE],
    ["when the latest release has no Linux files", true, "1.0.208"],
  ])("%s, the pages say nothing of Linux downloads", async (_, launched, version) => {
    const site = createApp({ store: new MemoryStore(), linuxLaunched: launched, latest: async () => version });
    const routes: Record<string, unknown> = site;
    for (const path of ["/", "/en"]) {
      const page = await (await (routes[path] as { GET(r: Request): Promise<Response> }).GET(new Request(`http://local${path}`))).text();
      expect(page).not.toContain('id="linux"');
      expect(page).not.toContain("#linux");
      expect(page).not.toContain("flathub");
      expect(page).not.toContain("/download/linux");
      expect(page).not.toContain('classList.add("linux")');
      expect(page).not.toContain("<!-- ");
    }
  });

  const pageOf = async (path: string, launched: boolean) => {
    const site = createApp({ store: new MemoryStore(), linuxLaunched: launched, latest: async () => FIRST_LINUX_RELEASE });
    const routes: Record<string, unknown> = site;
    return (await (routes[path] as { GET(r: Request): Promise<Response> }).GET(new Request(`http://local${path}`))).text();
  };

  test.each([
    ["/", "<title>Bientôt · suivi gratuit des heures de travail pour Windows et Linux</title>", "sous Windows 11 et Linux, sans rien saisir", "pour Windows et Linux</p>", "sur Linux, Mac ou Windows&nbsp;10&nbsp;?", "Sous Linux, oui"],
    ["/en", "<title>Bientôt · free working hours tracker for Windows and Linux</title>", "on Windows 11 and Linux with nothing to type", "for Windows and Linux</p>", "Does Bientôt work on Linux, Mac or Windows&nbsp;10?", "On Linux, yes"],
  ])("once Linux is out, %p names Linux in its title, description, eyebrow, FAQ and structured data", async (path, title, description, eyebrow, question, answer) => {
    const page = await pageOf(path, true);
    expect(page).toContain(title);
    expect(page).toContain(eyebrow);
    expect(page).toContain(question);
    expect(page).toContain(answer);
    expect(page).toContain('"operatingSystem":"Windows 11, Linux"');
    expect(page).not.toContain('"operatingSystem":"Windows 11"');
    expect(page.match(/<meta name="description" content="([^"]*)"/)![1]).toContain(description);
    const faq = page.match(/<script type="application\/ld\+json">(\{"@context":"https:\/\/schema.org","@type":"FAQPage"[\s\S]*?)<\/script>/)![1]!;
    expect(JSON.parse(faq).mainEntity.some((q: { acceptedAnswer: { text: string } }) => q.acceptedAnswer.text.startsWith(answer))).toBe(true);
    expect(faq).toContain(`href=\\"https://bientot.dev${path}#linux\\"`);
    expect(faq).not.toContain('href=\\"#linux\\"');
    expect(page).not.toContain("<!-- ");
  });

  test.each([
    ["/", "<title>Bientôt · suivi gratuit des heures de travail pour Windows</title>", "pour Windows</p>"],
    ["/en", "<title>Bientôt · free working hours tracker for Windows</title>", "for Windows</p>"],
  ])("until Linux is out, %p keeps its Windows wording", async (path, title, eyebrow) => {
    const page = await pageOf(path, false);
    expect(page).toContain(title);
    expect(page).toContain(eyebrow);
    expect(page).toContain('"operatingSystem":"Windows 11"');
    expect(page).not.toContain("Windows et Linux");
    expect(page).not.toContain("Windows and Linux");
    expect(page).not.toContain("Windows 11, Linux");
    expect(page).not.toContain("<!-- ");
  });

  test.each([
    ["1.0.226", true],
    ["1.0.227", true],
    ["1.0.1000", true],
    ["1.1.0", true],
    ["2.0.0", true],
    ["1.0.225", false],
    ["1.0.208", false],
    ["0.2.0-alpha.53", false],
    ["1.0.226-rc.1", false],
    ["1.0.227-rc.1", true],
  ])("release %p holds the Linux files: %p", (version, holds) => {
    expect(holdsLinuxFiles(version)).toBe(holds);
  });
});

describe("the script that marks a Linux visitor", () => {
  const LINUX = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";
  const ARM = "Mozilla/5.0 (X11; Linux aarch64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
  const CHROME_LINUX = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
  const WINDOWS = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
  const ANDROID = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";

  const scriptOf = async (path: string) => {
    const site = createApp({ store: new MemoryStore(), linuxLaunched: true, latest: async () => FIRST_LINUX_RELEASE });
    const routes: Record<string, unknown> = site;
    const page = await (await (routes[path] as { GET(r: Request): Promise<Response> }).GET(new Request(`http://local${path}`))).text();
    return page.match(/<script>(\/\* Linux[\s\S]*?)<\/script>/)![1]!;
  };

  // Runs the page's script against a browser that reports `userAgent`, and, when given, the
  // architecture that Chromium's `userAgentData` reports (or `null` when it refuses to say).
  const classesFor = async (userAgent: string, architecture?: string | null) => {
    const classes = new Set<string>();
    const userAgentData =
      architecture === undefined
        ? undefined
        : { getHighEntropyValues: async () => (architecture === null ? Promise.reject(new Error("denied")) : { architecture }) };
    const document = { documentElement: { classList: { add: (name: string) => classes.add(name) } } };
    new Function("navigator", "document", await scriptOf("/"))({ userAgent, userAgentData }, document);
    await new Promise((resolve) => setTimeout(resolve, 0));
    return [...classes].sort();
  };

  test("both pages carry the same script", async () => {
    expect(await scriptOf("/en")).toBe(await scriptOf("/"));
  });

  test.each([
    ["Windows", [], WINDOWS, undefined],
    ["Android", [], ANDROID, undefined],
    ["Linux on Intel or AMD", ["linux"], LINUX, undefined],
    ["Linux on ARM, named in the User-Agent", ["arm", "linux"], ARM, undefined],
    ["Chromium on Linux that reports an ARM processor", ["arm", "linux"], CHROME_LINUX, "arm"],
    ["Chromium on Linux that reports an x86 processor", ["linux"], CHROME_LINUX, "x86"],
    ["Chromium on Linux that does not say its processor", ["linux"], CHROME_LINUX, null],
    ["Chromium on Windows that reports an ARM processor", [], WINDOWS, "arm"],
  ])("%s gets the classes %p", async (_, classes, userAgent, architecture) => {
    expect(await classesFor(userAgent, architecture)).toEqual(classes);
  });
});

describe("the site", () => {
  // The site's routes are generated, so the app's type does not name them.
  const get = async (path: string) => {
    const routes: Record<string, unknown> = app;
    const route = routes[path] as { GET?: (request: Request) => Response | Promise<Response> } | undefined;
    return route?.GET ? route.GET(new Request(`http://local${path}`)) : null;
  };
  const html = async (path = "/") => (await get(path))!.text();

  test("/ serves the page, which offers the Microsoft Store first and the installer through /download/windows", async () => {
    const response = (await get("/"))!;
    expect(response.headers.get("content-type")).toBe("text/html; charset=utf-8");
    const page = await response.text();
    expect(page).toContain("<title>Bientôt");
    expect(page.indexOf('href="https://apps.microsoft.com/detail/9N4FL1HRF4KL"')).toBeGreaterThan(-1);
    expect(page.indexOf('href="https://apps.microsoft.com/detail/9N4FL1HRF4KL"')).toBeLessThan(page.indexOf('href="/download/windows"'));
    expect(page).not.toContain("<!-- head -->");
  });

  test("the CDN answers with the page it has while it fetches a fresh one", async () => {
    for (const path of ["/", "/en"]) {
      const response = (await get(path))!;
      expect(response.headers.get("cache-control")).toBe("public, max-age=300");
      expect(response.headers.get("vercel-cdn-cache-control")).toBe("max-age=300, stale-while-revalidate=2592000");
    }
  });

  test("the page names the latest release's version", async () => {
    const page = await html();
    expect(page).toContain('<p class="btn-note btn-note--windows">Le programme d’installation (version <span class="nb">0.2.0-alpha.53</span>) met l’application à jour automatiquement.');
    expect(page).not.toContain("<!-- version -->");
  });

  test("the page leaves the version out while GitHub does not tell it, and asks again a minute later", async () => {
    const answers = [null, "0.2.0-alpha.54"];
    let asked = 0;
    app = createApp({ store: new MemoryStore(), now: () => clock, latest: async () => answers[asked++] ?? null });
    expect(await html()).toContain('<p class="btn-note btn-note--windows">Le programme d’installation met l’application à jour automatiquement.');
    await html();
    expect(asked).toBe(1);
    clock = new Date(clock.getTime() + 60_000);
    expect(await html()).toContain(`(version <span class="nb">0.2.0-alpha.54</span>)`);
    clock = new Date(clock.getTime() + 300_000);
    await html();
    expect(asked).toBe(2);
  });

  test("the page keeps the version it knows while GitHub is slow or does not answer", async () => {
    let answer: (version: string | null) => void = () => {};
    let asked = 0;
    app = createApp({
      store: new MemoryStore(),
      now: () => clock,
      latest: () => (asked++ === 0 ? Promise.resolve("0.2.0-alpha.53") : new Promise((resolve) => (answer = resolve))),
    });
    expect(await html()).toContain(`(version <span class="nb">0.2.0-alpha.53</span>)`);
    clock = new Date(clock.getTime() + 600_000);
    expect(await html()).toContain(`(version <span class="nb">0.2.0-alpha.53</span>)`);
    expect(asked).toBe(2);
    answer(null);
    await Bun.sleep(0);
    expect(await html()).toContain(`(version <span class="nb">0.2.0-alpha.53</span>)`);
  });

  test("/en serves the page in English, with the installer's version", async () => {
    const page = await html("/en");
    expect(page).toStartWith('<!doctype html>\n<html lang="en">');
    expect(page).toContain("<title>Bientôt · free working hours tracker for Windows</title>");
    expect(page).toContain('<p class="btn-note btn-note--windows">The installer (version <span class="nb">0.2.0-alpha.53</span>) keeps the app up to date.');
    expect(page.indexOf('href="https://apps.microsoft.com/detail/9N4FL1HRF4KL"')).toBeLessThan(page.indexOf('href="/download/windows"'));
    expect(page).not.toContain("<!-- ");
  });

  // Search engines show each reader the homepage in their language, the English one by default.
  test.each([
    ["/", "fr_FR", "en_US"],
    ["/en", "en_US", "fr_FR"],
  ])("%p names its translation, and each page links to the other", async (path, locale, alternate) => {
    const page = await html(path);
    expect(page).toContain(`<link rel="canonical" href="https://bientot.dev${path}">`);
    expect(page).toContain('<link rel="alternate" hreflang="fr" href="https://bientot.dev/">');
    expect(page).toContain('<link rel="alternate" hreflang="en" href="https://bientot.dev/en">');
    expect(page).toContain('<link rel="alternate" hreflang="x-default" href="https://bientot.dev/en">');
    expect(page).toContain(`<meta property="og:locale" content="${locale}">`);
    expect(page).toContain(`<meta property="og:locale:alternate" content="${alternate}">`);
    expect(page).toContain(path === "/" ? '<a href="/en" hreflang="en" lang="en">English</a>' : '<a href="/" hreflang="fr" lang="fr">Français</a>');
  });

  test("the statistics page, in French only, names no translation", async () => {
    const page = await html("/statistiques");
    expect(page).not.toContain("hreflang");
    expect(page).not.toContain("og:locale:alternate");
  });

  // The two homepages are one design, and so are the two help pages: only the words differ.
  test.each([
    ["/en", "/"],
    ["/en/help/show-the-icon", "/aide/afficher-l-icone"],
  ])("%p has the same styles as %p", async (english, french) => {
    const style = (page: string) => page.match(/<style>[\s\S]*?<\/style>/)![0];
    expect(style(await html(english))).toBe(style(await html(french)));
  });

  // The app opens these two addresses from the notice it shows on a desktop without a tray
  // (`shell::icon_help_url` in crates/bientot-app), in its language.
  const HELP = [
    ["/aide/afficher-l-icone", "fr", "Afficher l’icône de Bientôt", "/en/help/show-the-icon"],
    ["/en/help/show-the-icon", "en", "Show the Bientôt icon", "/aide/afficher-l-icone"],
  ] as const;

  test.each(HELP)("the help page %p answers in its language and names its translation", async (path, language, heading, twin) => {
    const response = (await get(path))!;
    expect(response.status).toBe(200);
    expect(response.headers.get("content-type")).toBe("text/html; charset=utf-8");
    const page = await response.text();
    expect(page).toStartWith(`<!doctype html>\n<html lang="${language}">`);
    expect(page).toContain(`<h1>${heading}</h1>`);
    expect(page).toContain(`<link rel="canonical" href="https://bientot.dev${path}">`);
    expect(page).toContain(`<link rel="alternate" hreflang="${language === "fr" ? "en" : "fr"}" href="https://bientot.dev${twin}">`);
    expect(page).toContain(`<meta property="og:locale" content="${language === "fr" ? "fr_FR" : "en_US"}">`);
    expect(page).toContain(`<a href="${twin}" hreflang="${language === "fr" ? "en" : "fr"}"`);
    expect(page).not.toContain("<!-- ");
  });

  test.each(HELP)("the help page %p stays out of search engines and the sitemap until Linux is out", async (path) => {
    const page = await html(path);
    const sitemap = await html("/sitemap.xml");
    expect(page.includes('<meta name="robots" content="noindex">')).toBe(!LINUX_LAUNCHED);
    expect(sitemap.includes(`<loc>https://bientot.dev${path}</loc>`)).toBe(LINUX_LAUNCHED);
    expect(sitemap).toContain("<loc>https://bientot.dev/</loc>");
  });

  test("the pages that search engines index carry no noindex", async () => {
    for (const path of ["/", "/en", "/statistiques"]) expect(await html(path)).not.toContain('name="robots"');
  });

  // T186 decides how the site leads to the help pages once Linux is out.
  test.skipIf(LINUX_LAUNCHED)("until Linux is out, no page and not llms.txt lead to the help pages", async () => {
    for (const path of ["/", "/en", "/statistiques", "/llms.txt"]) {
      const text = await html(path);
      expect(text, path).not.toContain("/aide/");
      expect(text, path).not.toContain("/help/");
    }
  });

  test("the page describes itself for search engines and link previews", async () => {
    const page = await html();
    expect(page).toContain('<link rel="canonical" href="https://bientot.dev/">');
    expect(page).toContain('<meta property="og:image" content="https://bientot.dev/og/home.png">');
    expect(page).toContain('<meta name="twitter:card" content="summary_large_image">');
    expect(page).toContain(`<script defer crossorigin="anonymous" src="https://e.bientot.dev/static/array.js"></script>`);
    expect(page).toContain(`<script defer src="/analytics.js"></script>`);
    expect(page).not.toContain("/_vercel/");
  });

  // The domain, the repository and the theme keep the old name; the pages say it only to tell
  // that the app was renamed.
  test.each([
    ["/", "/", "L’application s’appelait WorkTime jusqu’en octobre&nbsp;2026."],
    ["/statistiques", "/", "L’application s’appelait WorkTime jusqu’en octobre&nbsp;2026."],
    ["/en", "/en", "The app was called WorkTime until October&nbsp;2026."],
    ["/aide/afficher-l-icone", "/", "L’application s’appelait WorkTime jusqu’en octobre&nbsp;2026."],
    ["/en/help/show-the-icon", "/en", "The app was called WorkTime until October&nbsp;2026."],
  ])("%p names the app Bientôt", async (path, home, renamed) => {
    const page = await (await get(path))!.text();
    expect(page).toContain(`<a class="brand" href="${home}">`);
    expect(page).toContain('<meta property="og:site_name" content="Bientôt">');
    expect(page).toContain(renamed);
    const rest = page
      .replace(/https:\/\/[^"\s]+/g, "")
      .replace(renamed, "")
      .replace("Thanaen/Bientot</a>", "")
      .replace("Thème WorkTime One", "");
    expect(rest).not.toContain("WorkTime");
  });

  test.each([
    ["/", "/og/home.png"],
    ["/en", "/og/home-en.png"],
    ["/aide/afficher-l-icone", "/og/home.png"],
    ["/en/help/show-the-icon", "/og/home-en.png"],
  ])("every local file %p links to is served", async (page, image) => {
    const paths = new Set(
      [...(await html(page)).matchAll(/(?:(?:href|src|content)="|url\(")(?:https:\/\/bientot\.dev)?(\/[\w./-]+\.\w+)"/g)].map(
        (match) => match[1] ?? "",
      ),
    );
    expect(paths).toContain(image);
    expect([...paths].filter((path) => path.startsWith("/fonts/")).sort()).toEqual(Object.keys(FONTS).sort());
    expect(paths).toContain("/analytics.js");
    for (const path of paths) {
      const response = await get(path);
      expect(response?.status, path).toBe(200);
      expect((await response!.arrayBuffer()).byteLength, path).toBeGreaterThan(100);
    }
  });

  // A font file's name carries a hash of its content (scripts/fonts/subset.py).
  test("font files may be kept for good", async () => {
    for (const path of Object.keys(FONTS)) {
      expect(path).toMatch(/^\/fonts\/(sans|mono)-\d00-(core|ext)\.[0-9a-f]{8}\.woff2$/);
      const response = (await get(path))!;
      expect(response.headers.get("content-type")).toBe("font/woff2");
      expect(response.headers.get("cache-control")).toBe("public, max-age=31536000, immutable");
    }
  });

  // While a Sans file loads, the text is drawn with Arial scaled to Plex, so nothing moves when it
  // arrives (scripts/fonts/subset.py, docs/perf/site.md).
  test.each(["/", "/en", "/statistiques", "/aide/afficher-l-icone", "/en/help/show-the-icon"])("%p draws its Sans text with a fallback scaled to Plex", async (page) => {
    const page_ = await html(page);
    const plex = [...page_.matchAll(/@font-face \{ font-family: "IBM Plex Sans"; font-weight: (\d+);/g)].map((m) => m[1]);
    const fallback = [...page_.matchAll(/@font-face \{ font-family: "Bientot Sans Fallback"; font-weight: (\d+); src: local\("Arial[^}]* size-adjust: \d+\.\d+%;/g)].map((m) => m[1]);
    expect(plex.length).toBeGreaterThan(0);
    expect(new Set(fallback)).toEqual(new Set(plex));
    expect(page_).toContain('--font-sans: "IBM Plex Sans", "Bientot Sans Fallback", "Segoe UI", system-ui, sans-serif;');
  });

  test.each(["/og/home.png", "/og/home-en.png"])("the share image %p is a 1200 × 630 PNG", async (path) => {
    const bytes = new DataView(await (await get(path))!.arrayBuffer());
    expect(bytes.getUint32(16)).toBe(1200);
    expect(bytes.getUint32(20)).toBe(630);
  });

  test("serves every screenshot of the Linux metainfo at the size it states", async () => {
    const metainfo = await Bun.file(new URL("../../packaging/linux/dev.bientot.Bientot.metainfo.xml", import.meta.url)).text();
    const images = [...metainfo.matchAll(/<image type="source" width="(\d+)" height="(\d+)"[^>]*>https:\/\/bientot\.dev(\/[^<]+)<\/image>/g)];
    expect(images).toHaveLength(6);
    for (const [, width, height, path] of images) {
      const response = (await get(path!))!;
      expect(response.headers.get("content-type")).toBe("image/png");
      const bytes = new DataView(await response.arrayBuffer());
      expect([bytes.getUint32(16), bytes.getUint32(20)]).toEqual([Number(width), Number(height)]);
    }
  });

  test("robots.txt points at the sitemap, which lists the page", async () => {
    expect(await (await get("/robots.txt"))!.text()).toContain("Sitemap: https://bientot.dev/sitemap.xml");
    const sitemap = await (await get("/sitemap.xml"))!.text();
    expect(sitemap).toContain("<loc>https://bientot.dev/</loc>");
    expect(sitemap).toContain("<loc>https://bientot.dev/en</loc>");
  });

  test("robots.txt lets crawlers follow the download link, so it is not indexed as a blocked page", async () => {
    const robots = await (await get("/robots.txt"))!.text();
    expect(robots).toContain("Disallow: /updates/");
    expect(robots).not.toMatch(/^Disallow: \/download/m);
  });

  test("llms.txt describes the app in plain text for AI assistants", async () => {
    const response = (await get("/llms.txt"))!;
    expect(response.headers.get("content-type")).toBe("text/plain; charset=utf-8");
    const text = await response.text();
    expect(text).toStartWith("# Bientôt\n\n> ");
    expect(text).toContain("https://apps.microsoft.com/detail/9N4FL1HRF4KL");
    expect(text).toContain("https://github.com/Thanaen/Bientot");
  });

  test.each(["/", "/en"])("the questions of the FAQ on %p are also given as FAQPage data, word for word", async (path) => {
    const page = await html(path);
    const scripts = [...page.matchAll(/<script type="application\/ld\+json">\n?(.*?)\n?<\/script>/g)].map((match) => JSON.parse(match[1]!));
    const faq = scripts.find((data) => data["@type"] === "FAQPage");
    const visible = page.match(/<section id="faq"[^>]*>[\s\S]*?<\/section>/)![0];
    expect(faq.mainEntity.length).toBe([...visible.matchAll(/<h3>/g)].length);
    expect(faq.mainEntity.length).toBeGreaterThan(4);
    for (const question of faq.mainEntity) {
      expect(question.name).toEndWith("?");
      expect(question.name).not.toMatch(/[<>]|&nbsp;/);
      expect(question.acceptedAnswer.text.replace(/<a href="https:\/\/[^"]+">|<\/a>/g, "")).not.toMatch(/[<>]|&nbsp;/);
    }
  });

  test("the IndexNow key file holds the key it is named after", async () => {
    expect(await (await get(`/${INDEXNOW_KEY}.txt`))!.text()).toBe(INDEXNOW_KEY);
  });

  describe("the plugin revocation list", () => {
    // The public half of the maintainer's offline key, the same as `REVOCATION_KEY` in the app.
    const PUBLIC_KEY = "o6SUgfWpEedZjSEkb0lQZF1eKiOyTId3CLD9fCjWaIo=";
    // Keys sorted, no whitespace, integers only: the text the signature covers (contracts/revocations.md).
    const canonical = (value: unknown): string =>
      Array.isArray(value)
        ? `[${value.map(canonical).join(",")}]`
        : value !== null && typeof value === "object"
          ? `{${Object.keys(value)
              .sort()
              .map((key) => `${JSON.stringify(key)}:${canonical((value as Record<string, unknown>)[key])}`)
              .join(",")}}`
          : JSON.stringify(value);
    const list = async () => {
      const response = (await get("/plugins/revocations.json"))!;
      expect(response.headers.get("content-type")).toBe("application/json");
      expect(response.headers.get("cache-control")).toBe("public, max-age=3600");
      return response.json();
    };

    test("is signed by the maintainer's offline key", async () => {
      const { signature, ...signed } = await list();
      const key = createPublicKey({ key: { kty: "OKP", crv: "Ed25519", x: Buffer.from(PUBLIC_KEY, "base64").toString("base64url") }, format: "jwk" });
      expect(verify(null, Buffer.from(canonical(signed)), key, Buffer.from(signature, "base64"))).toBe(true);
      expect(Number.isInteger(signed.version)).toBe(true);
      expect(Array.isArray(signed.revoked)).toBe(true);
    });

    // Past its expiry, installed copies ignore the list and keep the last one: sign a new one in time.
    test("stays valid for more than 30 days", async () => {
      const { expires } = await list();
      expect(Date.parse(expires) - Date.now()).toBeGreaterThan(30 * 86_400_000);
    });
  });

  test.each(["/", "/en"])("the structured data of %p is valid JSON naming the app, its source and its download", async (path) => {
    const json = (await html(path)).match(/<script type="application\/ld\+json">\n(.*)\n<\/script>/)?.[1];
    const graph = JSON.parse(json!)["@graph"];
    const app = graph.find((node: { "@type": string }) => node["@type"] === "SoftwareApplication");
    expect(app.name).toBe("Bientôt");
    expect(app.downloadUrl).toBe("https://apps.microsoft.com/detail/9N4FL1HRF4KL");
    expect(app.sameAs).toContain("https://github.com/Thanaen/Bientot");
  });

  test.each(["/fonts/OFL.txt", "/og/home.html", "/fonts/IBMPlexSans-Regular.ttf", "/fonts/IBMPlexSans-Regular.woff2"])("serves no file at %p", async (path) => {
    expect(await get(path)).toBeNull();
  });
});

describe("the statistics", () => {
  const page = (headers: Record<string, string> = {}) =>
    app["/statistiques"].GET(new Request("http://local/statistiques", { headers }));
  const file = (name: string) =>
    app["/statistiques/:file"].GET(Object.assign(new Request(`http://local/statistiques/${name}`), { params: { file: name } }));
  const pings = async (count: number, channel = "direct", version = "0.2.0") => {
    for (let i = 0; i < count; i++) await ping({ version, channel, first_this_month: true });
  };

  test("shows nothing but a notice below 10 installations", async () => {
    await pings(9);
    clock = new Date("2026-10-13T08:00:00Z");
    const html = await (await page()).text();
    expect(html).toContain("Pas encore de chiffres");
    expect(html).not.toContain('class="kpis"');
  });

  test("leaves out the current day and caches until the next one", async () => {
    clock = new Date("2026-10-31T09:00:00Z");
    await pings(12);
    await pings(30, "zip", "0.1.0-alpha.250");
    clock = new Date("2026-11-01T09:00:00Z");
    await pings(15);
    const response = await page();
    expect(response.headers.get("cache-control")).toBe("public, max-age=600");
    // 09:00 to 00:05 the next day.
    expect(response.headers.get("vercel-cdn-cache-control")).toBe("max-age=54300, stale-while-revalidate=3600");
    const html = await response.text();
    expect(html).toContain("Installations actives en octobre");
    expect(html).toContain("Données jusqu’au 31 octobre 2026");
    expect(await (await file("quotidien.csv")).text()).toBe("jour,installations\n2026-10-31,42\n");
  });

  test("publishes a month once it is over", async () => {
    clock = new Date("2026-10-30T09:00:00Z");
    await pings(12);
    clock = new Date("2026-10-31T09:00:00Z");
    expect(await (await page()).text()).toContain("Pas encore de chiffres");
    expect(await (await file("mensuel.csv")).text()).toBe("mois,actives,moyenne_jour,pic_jour\n");
    expect(await (await file("quotidien.csv")).text()).toBe("jour,installations\n2026-10-30,12\n");
  });

  test("still shows the earlier months when the last one is under 10", async () => {
    clock = new Date("2026-09-15T09:00:00Z");
    await pings(100);
    clock = new Date("2026-10-15T09:00:00Z");
    await pings(5);
    clock = new Date("2026-11-01T09:00:00Z");
    const html = await (await page()).text();
    expect(html).toContain('class="kpis"');
    expect(html).toContain("Installations actives en octobre");
    expect(html).toContain("septembre 2026 100");
    expect(html).toContain("Septembre&nbsp;: 100");
    expect(html).not.toContain("Par mode d’installation");
  });

  test("names the Linux channels and splits Linux by desktop and session from 10 installations", async () => {
    const linuxPings = async (count: number, channel: string, desktop: string, session: string) => {
      for (let i = 0; i < count; i++) await ping({ version: "1.0.0", channel, first_this_month: true, desktop, session });
    };
    clock = new Date("2026-10-15T09:00:00Z");
    await pings(40, "store", "1.0.0");
    await linuxPings(9, "flatpak", "gnome", "wayland");
    clock = new Date("2026-11-01T09:00:00Z");
    const few = await (await page()).text();
    // 9 Linux installations: no Linux card, and Flathub alone joins « autres ».
    expect(few).not.toContain('id="by-desktop"');
    expect(few).not.toContain("<span>Flathub</span>");

    clock = new Date("2026-11-15T09:00:00Z");
    await pings(40, "store", "1.0.0");
    await linuxPings(12, "flatpak", "gnome", "wayland");
    await linuxPings(11, "appimage", "kde", "x11");
    clock = new Date("2026-12-01T09:00:00Z");
    const html = await (await page()).text();
    expect(html).toContain("<span>Flathub</span>");
    expect(html).toContain("<span>AppImage</span>");
    expect(html).toContain('<h2 id="by-desktop">Sous Linux, par bureau</h2>');
    expect(html).toContain('<span class="lab">GNOME</span>');
    expect(html).toContain('<span class="lab">KDE</span>');
    expect(html).toContain('<h2 id="by-session">Sous Linux, par session</h2>');
    expect(html).toContain('<span class="lab">Wayland</span>');
    expect(html).toContain('<span class="lab">X11</span>');
    expect(await (await file("details.csv")).text()).toContain("2026-11,bureau,gnome,10\n2026-11,bureau,kde,10\n2026-11,session,wayland,10\n2026-11,session,x11,10\n");
  });

  test("serves the open data files, readable from other sites", async () => {
    clock = new Date("2026-10-31T09:00:00Z");
    await pings(12);
    clock = new Date("2026-11-01T09:00:00Z");
    const csv = await file("details.csv");
    expect(csv.headers.get("content-type")).toBe("text/csv; charset=utf-8");
    expect(csv.headers.get("access-control-allow-origin")).toBe("*");
    expect(await csv.text()).toBe("mois,par,valeur,actives\n2026-10,version,0.2.0,10\n2026-10,mode,direct,10\n");
    expect(await (await file("mensuel.json")).json()).toEqual([{ mois: "2026-10", actives: 12, moyenne_jour: null, pic_jour: 12 }]);
  });

  test("answers 304 to a browser that has the same day's figures", async () => {
    clock = new Date("2026-10-13T09:00:00Z");
    const etag = (await page()).headers.get("etag")!;
    expect((await page({ "if-none-match": etag })).status).toBe(304);
    expect((await page({ "if-none-match": `"other", W/${etag}` })).status).toBe(304);
    clock = new Date("2026-10-14T09:00:00Z");
    expect((await page({ "if-none-match": etag })).status).toBe(200);
  });

  test.each(["stats.csv", "mensuel.xml", "..", "mensuel.csv.bak"])("serves no file named %p", async (name) => {
    expect((await file(name)).status).toBe(404);
  });

  test("withholds a month without saying it is under 10", async () => {
    // A shown 10, a hidden 9 and 19 actives (the stats.test.ts case): March is withheld at 19.
    clock = new Date("2026-10-01T09:00:00Z");
    await pings(10);
    clock = new Date("2026-10-02T09:00:00Z");
    await pings(9);
    clock = new Date("2026-11-01T09:00:00Z");
    const alone = await (await page()).text();
    expect(alone).toContain("Pas encore de chiffres");
    expect(alone).not.toContain("Moins de 10");
  });

  test("labels a withheld month after a published one as not published", async () => {
    clock = new Date("2026-09-15T09:00:00Z");
    await pings(100);
    clock = new Date("2026-10-01T09:00:00Z");
    await pings(10);
    clock = new Date("2026-10-02T09:00:00Z");
    await pings(9);
    clock = new Date("2026-11-01T09:00:00Z");
    expect(await (await file("mensuel.csv")).text()).toBe("mois,actives,moyenne_jour,pic_jour\n2026-09,100,,100\n2026-10,,,10\n");
    const html = await (await page()).text();
    expect(html).toContain('Installations actives en octobre</span><span class="v small">non publié</span>');
    expect(html).toContain("octobre 2026 non publié");
  });

  test("the homepage links to the page, and the sitemap lists it", async () => {
    const routes: Record<string, { GET(request: Request): Response | Promise<Response> }> = app as never;
    const get = (path: string) => routes[path]!.GET(new Request(`http://local${path}`));
    expect(await (await get("/")).text()).toContain('href="/statistiques"');
    expect(await (await get("/sitemap.xml")).text()).toContain("<loc>https://bientot.dev/statistiques</loc>");
  });

  test("the page carries the site's head", async () => {
    const html = await (await page()).text();
    expect(html).toContain("<title>Statistiques · Bientôt</title>");
    expect(html).toContain('<link rel="canonical" href="https://bientot.dev/statistiques">');
    expect(html).toContain(`<script defer src="/analytics.js"></script>`);
    expect(html).not.toContain("<!-- head -->");
  });
});

// Through Bun.serve, with the Host header Vercel passes for each of the project's domains.
describe("the two domains", () => {
  let server: ReturnType<typeof Bun.serve>;
  beforeEach(() => {
    server = Bun.serve({ port: 0, routes: app, fetch: () => new Response(null, { status: 404 }) });
  });
  afterEach(() => server.stop(true));
  const call = (host: string, path: string, init: RequestInit = {}) =>
    fetch(new URL(path, server.url), { ...init, redirect: "manual", headers: { host } });
  const signal = JSON.stringify({ version: "0.2.0-alpha.37", channel: "direct", first_this_month: true });

  // What installed copies, old builds included, and other sites call. The usage signal follows no
  // redirect, so all of these answer on the old domain exactly as on the new one.
  test.each([
    ["POST", "/v1/ping"],
    ["GET", "/updates/releases.win.json"],
    ["GET", "/updates/Thanaen.WorkTime-0.2.0-alpha.37-full.nupkg"],
    ["GET", "/updates/Thanaen.WorkTime-win-Portable.zip"],
    ["GET", "/updates/RELEASES"],
    ["GET", "/download"],
    ["GET", "/download/windows"],
    ["GET", "/statistiques/mensuel.csv"],
    ["GET", "/robots.txt"],
    ["GET", "/sitemap.xml"],
    ["GET", "/og/home.png"],
    ["GET", Object.keys(FONTS)[0]!],
    ["GET", "/analytics.js"],
    ["GET", "/favicon.ico"],
  ])("%s %s answers on worktime.thanaen.dev as on bientot.dev", async (method, path) => {
    const init = method === "POST" ? { method, body: signal } : { method };
    const before = await call("worktime.thanaen.dev", path, init);
    const after = await call("bientot.dev", path, init);
    expect(before.status).not.toBe(301);
    expect(before.status).toBe(after.status);
    expect(before.headers.get("location")).toBe(after.headers.get("location"));
    expect(Buffer.from(await before.arrayBuffer()).equals(Buffer.from(await after.arrayBuffer()))).toBe(true);
  });

  test("the old domain records the signal without a redirect", async () => {
    const response = await call("worktime.thanaen.dev", "/v1/ping", { method: "POST", body: signal });
    expect(response.status).toBe(204);
    expect(response.headers.get("location")).toBeNull();
  });

  test("the old domain still points the feed and the installer at the GitHub releases", async () => {
    const releases = "https://github.com/Thanaen/Bientot/releases/latest/download";
    const feed = await call("worktime.thanaen.dev", "/updates/releases.win.json");
    expect(feed.status).toBe(302);
    expect(feed.headers.get("location")).toBe(`${releases}/releases.win.json`);
    const setup = await call("worktime.thanaen.dev", "/download");
    expect(setup.status).toBe(302);
    expect(setup.headers.get("location")).toBe(`${releases}/Bientot-Setup.exe`);
  });

  test.each([
    ["/", "https://bientot.dev/"],
    ["/en", "https://bientot.dev/en"],
    ["/statistiques", "https://bientot.dev/statistiques"],
    ["/aide/afficher-l-icone", "https://bientot.dev/aide/afficher-l-icone"],
    ["/en/help/show-the-icon", "https://bientot.dev/en/help/show-the-icon"],
    ["/?utm_source=x", "https://bientot.dev/?utm_source=x"],
  ])("the old domain moves the page %p to bientot.dev", async (path, location) => {
    const response = await call("worktime.thanaen.dev", path);
    expect(response.status).toBe(301);
    expect(response.headers.get("location")).toBe(location);
  });

  test.each([
    ["/", "https://bientot.dev/"],
    ["/en", "https://bientot.dev/en"],
    ["/statistiques", "https://bientot.dev/statistiques"],
    ["/aide/afficher-l-icone", "https://bientot.dev/aide/afficher-l-icone"],
    ["/en/help/show-the-icon", "https://bientot.dev/en/help/show-the-icon"],
  ])("bientot.dev serves the page %p", async (path, canonical) => {
    const response = await call("bientot.dev", path);
    expect(response.status).toBe(200);
    expect(await response.text()).toContain(`<link rel="canonical" href="${canonical}">`);
  });
});

describe("HEAD", () => {
  const head = async (path: string, params: Record<string, string> = {}) => {
    const route = app[path as keyof typeof app] as { GET(r: Request): Response | Promise<Response>; HEAD?(r: Request): Response | Promise<Response> };
    const request = () => Object.assign(new Request(`http://local${path}`), { params });
    return { get: await route.GET(request()), head: await route.HEAD?.(request()) };
  };

  test.each([
    ["/", {}],
    ["/en", {}],
    ["/statistiques", {}],
    ["/aide/afficher-l-icone", {}],
    ["/en/help/show-the-icon", {}],
    ["/robots.txt", {}],
    ["/sitemap.xml", {}],
    ["/og/home.png", {}],
    ["/download", {}],
    ["/download/windows", {}],
    ["/download/linux", {}],
    ["/download/linux-arm64", {}],
    ["/statistiques/:file", { file: "mensuel.csv" }],
    ["/updates/:file", { file: "releases.win.json" }],
  ])("%s answers like its GET, without the body", async (path, params) => {
    const { get, head: answer } = await head(path, params);
    expect(answer?.status).toBe(get.status);
    expect(Object.fromEntries(answer!.headers)).toEqual(Object.fromEntries(get.headers));
    expect(answer!.body).toBeNull();
  });
});
