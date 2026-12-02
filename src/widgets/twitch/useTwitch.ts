import { useEffect, useState } from "react";
import { api } from "../../lib/api";
import { gameModeOn } from "../../lib/gameMode";

export interface TwitchStats {
  loaded: boolean;
  live: boolean;
  unavailable: boolean;
  viewers: number | null;
  uptime: string | null;
  followers: string | null;
  avatar: string | null;
  title: string | null;
  category: string | null;
}
const empty = (): TwitchStats => ({
  loaded: false,
  live: false,
  unavailable: false,
  viewers: null,
  uptime: null,
  followers: null,
  avatar: null,
  title: null,
  category: null,
});
const requests = new Map<string, Promise<string | null>>();
const responses = new Map<string, { value: string; at: number }>();
function putBounded<V>(map: Map<string, V>, key: string, value: V, max: number) {
  map.delete(key);
  if (map.size >= max) {
    const oldest = map.keys().next().value;
    if (oldest !== undefined) map.delete(oldest);
  }
  map.set(key, value);
}
async function get(path: string, channel: string): Promise<string | null> {
  const key = `${path}/${channel.toLowerCase()}`;
  const cached = responses.get(key);
  if (cached && Date.now() - cached.at < 15000) return cached.value;
  const pending = requests.get(key);
  if (pending) return pending;
  const task = (async () => {
    try {
      const value =
        (
          await api.httpGet(`https://decapi.me/twitch/${path}/${encodeURIComponent(channel.toLowerCase())}`)
        ).trim() || null;
      if (value) {
        putBounded(responses, key, { value, at: Date.now() }, 256);
      }
      return value;
    } catch {
      return null;
    } finally {
      requests.delete(key);
    }
  })();
  requests.set(key, task);
  return task;
}
function text(v: string | null) {
  return v && !/^(ERR$|error\b|user not found|channel not found|no user|invalid|not found)/i.test(v)
    ? v
    : null;
}
function avatarUrl(v: string | null) {
  try {
    const u = new URL(v ?? "");
    return u.protocol === "https:" &&
      (u.hostname === "static-cdn.jtvnw.net" || u.hostname.endsWith(".jtvnw.net"))
      ? u.href
      : null;
  } catch {
    return null;
  }
}
/** Profile picture: official API when signed in, otherwise decapi.me (cached 10 minutes). */
const avatarCache = new Map<string, { value: string; at: number }>();
export async function getAvatar(channel: string) {
  const k = channel.toLowerCase();
  let cached = avatarCache.get(k);
  // Reuse the last valid profile URL across WebViews when storage is available.
  try {
    if (!cached) {
      const saved = JSON.parse(localStorage.getItem("snow-avatar-cache") || "{}")[k];
      if (saved && avatarUrl(saved.value) && Number.isFinite(saved.at)) cached = saved;
    }
  } catch {
    /* storage optional */
  }
  if (cached && Date.now() - cached.at < 600000) return cached.value;
  const official = await api.twitchChannel(channel, false).catch(() => null);
  const v = avatarUrl(official?.avatar ?? null) ?? avatarUrl(await get("avatar", channel));
  if (v) {
    const entry = { value: v, at: Date.now() };
    putBounded(avatarCache, k, entry, 128);
    try {
      const saved = JSON.parse(localStorage.getItem("snow-avatar-cache") || "{}");
      saved[k] = entry;
      const entries = Object.entries(saved).slice(-128);
      localStorage.setItem("snow-avatar-cache", JSON.stringify(Object.fromEntries(entries)));
    } catch {
      /* storage optional */
    }
  }
  return v;
}
export function previewUrl(channel: string) {
  const login = channel.trim().toLowerCase();
  return /^[a-z0-9_]{1,25}$/.test(login)
    ? `https://static-cdn.jtvnw.net/previews-ttv/live_user_${login}-320x180.jpg?v=${Math.floor(Date.now() / 120000)}`
    : null;
}
/** "2h 05m" / "14m" since the stream started. */
export function uptimeSince(startedAt: string | null, now = Date.now()): string | null {
  const start = startedAt ? Date.parse(startedAt) : NaN;
  if (!Number.isFinite(start)) return null;
  const minutes = Math.max(0, Math.floor((now - start) / 60000));
  const hours = Math.floor(minutes / 60);
  return hours ? `${hours}h ${String(minutes % 60).padStart(2, "0")}m` : `${minutes}m`;
}

/**
 * Stats from the official Twitch API, or null when nobody is signed in (or it failed),
 * in which case the caller uses decapi.me.
 */
async function officialStats(channel: string, wantFollowers: boolean): Promise<TwitchStats | null> {
  try {
    const info = await api.twitchChannel(channel, wantFollowers);
    return {
      loaded: true,
      live: info.live,
      unavailable: !info.found,
      viewers: info.live ? info.viewers : null,
      uptime: info.live ? uptimeSince(info.startedAt) : null,
      followers: info.followers != null ? info.followers.toLocaleString("en-US") : null,
      avatar: avatarUrl(info.avatar),
      title: info.live ? info.title : null,
      category: info.live ? info.category : null,
    };
  } catch {
    return null;
  }
}

const cachedStats = new Map<string, { at: number; stats: TwitchStats }>();
function recent(channel: string): TwitchStats {
  try {
    const k = channel.trim().toLowerCase();
    const entry = cachedStats.get(k) ?? JSON.parse(localStorage.getItem("snow-twitch-status") || "{}")[k];
    if (entry && Date.now() - entry.at < 90000) return entry.stats;
  } catch {}
  return empty();
}
function remember(channel: string, stats: TwitchStats) {
  if (stats.unavailable) return;
  const k = channel.trim().toLowerCase();
  const entry = { at: Date.now(), stats };
  putBounded(cachedStats, k, entry, 128);
  try {
    const all = JSON.parse(localStorage.getItem("snow-twitch-status") || "{}");
    all[k] = entry;
    localStorage.setItem(
      "snow-twitch-status",
      JSON.stringify(Object.fromEntries(Object.entries(all).slice(-128))),
    );
  } catch {}
}
export function useTwitch(
  channel: string,
  wantFollowers: boolean,
  details = false,
  profileIcon = false,
): TwitchStats {
  const key = `${channel.toLowerCase()}|${wantFollowers}|${details}|${profileIcon}`;
  const [current, setCurrent] = useState<{ key: string; stats: TwitchStats }>({
    key,
    stats: recent(channel),
  });
  useEffect(() => {
    let dead = false,
      pending = false;
    const load = async () => {
      if (dead || pending) return;
      pending = true;
      try {
        if (!/^[a-z0-9_]{1,25}$/i.test(channel.trim())) {
          if (!dead) setCurrent({ key, stats: { ...empty(), loaded: true, unavailable: true } });
          return;
        }
        const official = await officialStats(channel.trim(), details && wantFollowers);
        if (official) {
          if (!dead) {
            remember(channel, official);
            setCurrent({ key, stats: official });
          }
          return;
        }
        const [v, a] = await Promise.all([get("viewercount", channel.trim()), getAvatar(channel.trim())]);
        if (dead) return;
        const live = v != null && /^\d+$/.test(v),
          offline = v != null && /offline|not live/i.test(v);
        const early = {
          ...empty(),
          loaded: true,
          live,
          unavailable: !live && (!offline || !a),
          viewers: live ? Number(v) : null,
          avatar: a,
        };
        if (!dead) {
          remember(channel, early);
          setCurrent((old) => ({
            key,
            stats:
              details && early.live && old.key === key && old.stats.live
                ? {
                    ...old.stats,
                    ...early,
                    title: old.stats.title,
                    category: old.stats.category,
                    uptime: old.stats.uptime,
                    followers: old.stats.followers,
                  }
                : early,
          }));
        }
        if (!details) return;
        const [u, f, t, g] = await Promise.all([
          details && live ? get("uptime", channel.trim()) : Promise.resolve(null),
          details && wantFollowers ? get("followcount", channel.trim()) : Promise.resolve(null),
          details && live ? get("title", channel.trim()) : Promise.resolve(null),
          details && live ? get("game", channel.trim()) : Promise.resolve(null),
        ]);
        if (!dead)
          setCurrent({
            key,
            stats: {
              loaded: true,
              live,
              unavailable: !live && (!offline || !a),
              viewers: live ? Number(v) : null,
              uptime: text(u),
              followers: f && /^[\d,]+$/.test(f) ? f : null,
              avatar: a,
              title: text(t),
              category: text(g),
            },
          });
      } finally {
        pending = false;
      }
    };
    void load();
    // v0.9 Game mode: skip the minute's poll while a fullscreen game hides the bar.
    const timer = window.setInterval(() => {
      if (!gameModeOn()) void load();
    }, 60000);
    return () => {
      dead = true;
      window.clearInterval(timer);
    };
  }, [key, channel, wantFollowers, details, profileIcon]);
  return current.key === key ? current.stats : recent(channel);
}
