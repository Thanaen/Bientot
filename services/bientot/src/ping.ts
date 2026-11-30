// The daily signal Bientôt sends, and the only shape the service accepts.
// README.md says what is sent and what is kept.

export const CHANNELS = ["store", "direct", "zip", "flatpak", "appimage"] as const;
export type Channel = (typeof CHANNELS)[number];
const LINUX_CHANNELS: readonly Channel[] = ["flatpak", "appimage"];

// Sent by Linux builds only, from closed lists: the app maps any other desktop to `other`.
export const DESKTOPS = ["gnome", "kde", "cinnamon", "xfce", "other"] as const;
export type Desktop = (typeof DESKTOPS)[number];
export const SESSIONS = ["wayland", "x11"] as const;
export type Session = (typeof SESSIONS)[number];

export interface Ping {
  version: string;
  channel: Channel;
  firstThisMonth: boolean;
  linux?: { desktop: Desktop; session: Session };
}

// 1.0.0, 1.0.102 (a direct release: main's commit count) or 1.0.0-alpha.3; bounded so nobody can
// store free text through it.
const VERSION = /^\d{1,3}\.\d{1,3}\.\d{1,5}(-[0-9A-Za-z.]{1,20})?$/;
const KEYS = "channel,first_this_month,version";
const LINUX_KEYS = "channel,desktop,first_this_month,session,version";

export const MAX_BODY_BYTES = 256;

export function parsePing(body: unknown): Ping | null {
  if (typeof body !== "object" || body === null || Array.isArray(body)) return null;
  const record = body as Record<string, unknown>;
  const keys = Object.keys(record).sort().join();
  if (keys !== KEYS && keys !== LINUX_KEYS) return null;

  const { version, channel, first_this_month, desktop, session } = record;
  if (typeof version !== "string" || !VERSION.test(version)) return null;
  if (!CHANNELS.includes(channel as Channel)) return null;
  if (typeof first_this_month !== "boolean") return null;
  const ping: Ping = { version, channel: channel as Channel, firstThisMonth: first_this_month };
  if (keys === KEYS) return ping;

  if (!LINUX_CHANNELS.includes(ping.channel)) return null;
  if (!DESKTOPS.includes(desktop as Desktop) || !SESSIONS.includes(session as Session)) return null;
  return { ...ping, linux: { desktop: desktop as Desktop, session: session as Session } };
}

export function utcDay(now: Date): string {
  return now.toISOString().slice(0, 10);
}
