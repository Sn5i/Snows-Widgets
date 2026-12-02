/**
 * Third-party emotes for Snow's Chat: BetterTTV, 7TV and FrankerFaceZ (global + the channel's).
 * Their public APIs are free and need no key. Results are cached for the window's life.
 */

export type EmoteProvider = "twitch" | "bttv" | "7tv" | "ffz";
/** name -> picture; `owner` = the channel a Twitch emote belongs to (your subscriptions). */
export type EmoteMap = Map<string, { url: string; provider: EmoteProvider; owner?: string }>;

/** Emote picker tabs, in order. */
export const EMOTE_TABS: { id: EmoteProvider; label: string }[] = [
  { id: "twitch", label: "Twitch" },
  { id: "7tv", label: "7TV" },
  { id: "bttv", label: "BTTV" },
  { id: "ffz", label: "FFZ" },
];
export type Providers = { bttv: boolean; seventv: boolean; ffz: boolean };

const cache = new Map<string, Promise<EmoteMap>>();

async function json(url: string): Promise<unknown> {
  const r = await fetch(url);
  if (!r.ok) throw new Error(String(r.status));
  return r.json();
}

type Bttv = { id: string; code: string };
async function bttv(roomId: string | null): Promise<EmoteMap> {
  const m: EmoteMap = new Map();
  const add = (list: Bttv[]) =>
    list.forEach((e) =>
      m.set(e.code, { url: `https://cdn.betterttv.net/emote/${e.id}/1x`, provider: "bttv" }),
    );
  if (roomId === null) add((await json("https://api.betterttv.net/3/cached/emotes/global")) as Bttv[]);
  else {
    const v = (await json(`https://api.betterttv.net/3/cached/users/twitch/${roomId}`)) as {
      channelEmotes?: Bttv[];
      sharedEmotes?: Bttv[];
    };
    add([...(v.channelEmotes ?? []), ...(v.sharedEmotes ?? [])]);
  }
  return m;
}

type SevenSet = { emotes?: { name: string; data?: { host?: { url: string } } }[] };
async function seventv(roomId: string | null): Promise<EmoteMap> {
  const m: EmoteMap = new Map();
  const set: SevenSet =
    roomId === null
      ? ((await json("https://7tv.io/v3/emote-sets/global")) as SevenSet)
      : (((await json(`https://7tv.io/v3/users/twitch/${roomId}`)) as { emote_set?: SevenSet }).emote_set ??
        {});
  for (const e of set.emotes ?? []) {
    const host = e.data?.host?.url;
    if (host) m.set(e.name, { url: `https:${host}/1x.webp`, provider: "7tv" });
  }
  return m;
}

type FfzSet = { emoticons?: { name: string; urls: Record<string, string> }[] };
async function ffz(roomId: string | null): Promise<EmoteMap> {
  const m: EmoteMap = new Map();
  const v = (await json(
    roomId === null
      ? "https://api.frankerfacez.com/v1/set/global"
      : `https://api.frankerfacez.com/v1/room/id/${roomId}`,
  )) as { sets?: Record<string, FfzSet>; default_sets?: number[] };
  const sets = v.sets ?? {};
  const ids = roomId === null ? (v.default_sets ?? []).map(String) : Object.keys(sets);
  for (const id of ids)
    for (const e of sets[id]?.emoticons ?? []) {
      const url = e.urls["1"];
      if (url) m.set(e.name, { url: url.startsWith("//") ? `https:${url}` : url, provider: "ffz" });
    }
  return m;
}

const loaders = { bttv, seventv, ffz } as const;

function load(provider: keyof typeof loaders, roomId: string | null) {
  const key = `${provider}:${roomId ?? "global"}`;
  let p = cache.get(key);
  if (!p) {
    // A provider that's down or doesn't know the channel just adds nothing.
    p = loaders[provider](roomId).catch(() => new Map() as EmoteMap);
    cache.set(key, p);
  }
  return p;
}

/** Every enabled provider's global + channel emotes. Channel emotes win over global ones. */
export async function loadEmotes(roomId: string, on: Providers): Promise<EmoteMap> {
  const order: (keyof typeof loaders)[] = ["ffz", "bttv", "seventv"];
  const enabled = order.filter((p) => (p === "seventv" ? on.seventv : on[p]));
  const maps = await Promise.all(enabled.flatMap((p) => [load(p, null), load(p, roomId)]));
  const all: EmoteMap = new Map();
  for (const m of maps) for (const [k, v] of m) all.set(k, v);
  return all;
}
