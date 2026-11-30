// The Velopack releases of Bientôt, published as GitHub Releases by the Release workflow
// (.github/workflows/release.yml). The installed app reads its feed at /updates/ (FEED_URL in
// crates/bientot-app/src/platform/direct.rs), and /download serves the installer, /download/linux
// and /download/linux-arm64 the AppImages: all stay at this address and redirect to the release
// files, wherever those live.

const RELEASES = "https://github.com/Thanaen/Bientot/releases";

// vpk names the files after the packId, Thanaen.WorkTime, which installed copies update by. The
// Release workflow also publishes the installer under the app's name, which /download serves.
export const SETUP = "Bientot-Setup.exe";

// The AppImages, which /download/linux and /download/linux-arm64 serve: the Release workflow copies
// vpk's Thanaen.WorkTime.AppImage and Thanaen.WorkTime-linux-arm64.AppImage under these names.
export const APPIMAGES = { linux: "Bientot-x86_64.AppImage", "linux-arm64": "Bientot-aarch64.AppImage" } as const;

// The packages vpk names after their version, which names their release: v<version>. A Linux
// package also names its channel after the version, which a pre-release label never starts with.
const PACKAGE =
  /^Thanaen\.WorkTime-(\d+\.\d+\.\d+(?:-(?!linux-)[0-9A-Za-z.]+)?)(?:-linux|-linux-arm64)?-(?:full|delta)\.nupkg$/;

// The version of the latest release, read from the address GitHub sends releases/latest to
// (…/releases/tag/v<version>), which costs no API quota. Null when GitHub does not answer in time.
export async function latestVersion(): Promise<string | null> {
  try {
    const response = await fetch(`${RELEASES}/latest`, { redirect: "manual", signal: AbortSignal.timeout(3000) });
    return VERSION_TAG.exec(response.headers.get("location") ?? "")?.[1] ?? null;
  } catch {
    return null;
  }
}

const VERSION_TAG = /\/releases\/tag\/v(\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+)?)$/;

// The files of which only the latest release's copy matters: its feed lists every package.
const LATEST = new Set([
  "releases.win.json",
  "releases.linux.json",
  "releases.linux-arm64.json",
  "Thanaen.WorkTime-win-Setup.exe",
  "Thanaen.WorkTime-win-Portable.zip",
  SETUP,
  "Bientot-Portable.zip",
  ...Object.values(APPIMAGES),
]);

// Where `file` is published, or null for a name the Release workflow never publishes.
export function releaseUrl(file: string): string | null {
  const version = PACKAGE.exec(file)?.[1];
  if (version) return `${RELEASES}/download/v${version}/${file}`;
  if (LATEST.has(file)) return `${RELEASES}/latest/download/${file}`;
  return null;
}

// A redirect nobody caches, so a new feed is read as soon as it is published.
export function redirect(location: string | null): Response {
  if (!location) return new Response(null, { status: 404 });
  return new Response(null, { status: 302, headers: { location, "cache-control": "no-store" } });
}
