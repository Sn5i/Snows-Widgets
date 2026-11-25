import { useEffect, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { api } from "../lib/api";
import PixelIcon from "../widgets/common/PixelIcon";
type Clip = Awaited<ReturnType<typeof api.listClips>>[number];
const canonKey = (s: string) =>
  s
    .replace(/^\\\\\?\\/, "")
    .replace(/\//g, "\\")
    .toLowerCase();
function ClipMedia({ path, player = false }: { path: string; player?: boolean }) {
  const [src, setSrc] = useState("");
  const [error, setError] = useState(false);
  useEffect(() => {
    let dead = false;
    setSrc("");
    setError(false);
    api
      .clipAccess(path)
      .then((p) => {
        if (!dead) setSrc(convertFileSrc(p));
      })
      .catch(() => {
        if (!dead) setError(true);
      });
    return () => {
      dead = true;
    };
  }, [path]);
  if (error)
    return (
      <div className="snow-clip-art flex-col gap-2">
        <PixelIcon name="recorder" size={32} />
        <span className="text-xs">
          {player ? "Playback unavailable — use external player" : "Preview unavailable"}
        </span>
      </div>
    );
  if (!src)
    return (
      <div className="snow-clip-art">
        <PixelIcon name="recorder" size={32} />
      </div>
    );
  return (
    <video
      key={src}
      className="snow-clip-preview"
      src={src}
      controls={player}
      preload="metadata"
      muted={!player}
      playsInline
      onError={() => setError(true)}
      onLoadedMetadata={(e) => {
        if (!player && Number.isFinite(e.currentTarget.duration)) {
          try {
            e.currentTarget.currentTime = Math.min(0.5, e.currentTarget.duration / 3);
          } catch {
            /* the first decoded frame is still usable */
          }
        }
      }}
    />
  );
}
export default function Clips({ dirs }: { dirs: string[] }) {
  const key = JSON.stringify([...new Set(dirs.length ? dirs : [""])]);
  const options = JSON.parse(key) as string[];
  const [selected, setSelected] = useState("");
  const dir = options.includes(selected) ? selected : options[0];
  const [clips, setClips] = useState<Clip[]>([]),
    [error, setError] = useState(""),
    [loading, setLoading] = useState(true),
    [refresh, setRefresh] = useState(0);
  const [query, setQuery] = useState(""),
    [sort, setSort] = useState("new"),
    [favOnly, setFavOnly] = useState(false),
    [page, setPage] = useState(0);
  const [favorites, setFavorites] = useState<string[]>(() => {
    try {
      const x = JSON.parse(localStorage.getItem("snow-clip-favorites") || "[]");
      return Array.isArray(x) ? x.filter((v) => typeof v === "string") : [];
    } catch {
      return [];
    }
  });
  const [playing, setPlaying] = useState<Clip | null>(null),
    [renaming, setRenaming] = useState<Clip | null>(null),
    [name, setName] = useState(""),
    [busy, setBusy] = useState(false);
  useEffect(() => {
    let dead = false;
    setLoading(true);
    setError("");
    setClips([]);
    setPlaying(null);
    setRenaming(null);
    setPage(0);
    api
      .listClips(dir)
      .then((v) => {
        if (!dead) setClips(v);
      })
      .catch((e) => {
        if (!dead) setError(String(e));
      })
      .finally(() => {
        if (!dead) setLoading(false);
      });
    return () => {
      dead = true;
    };
  }, [dir, refresh]);
  useEffect(() => {
    try {
      localStorage.setItem("snow-clip-favorites", JSON.stringify(favorites));
    } catch {}
  }, [favorites]);
  useEffect(() => {
    setPage(0);
  }, [query, sort, favOnly]);
  const filtered = clips
    .filter(
      (c) =>
        c.name.toLowerCase().includes(query.trim().toLowerCase()) &&
        (!favOnly || favorites.includes(canonKey(c.path))),
    )
    .sort((a, b) =>
      sort === "old"
        ? a.modified - b.modified
        : sort === "name"
          ? a.name.localeCompare(b.name)
          : sort === "size"
            ? b.bytes - a.bytes
            : b.modified - a.modified,
    );
  const pageSize = 24;
  const pages = Math.max(1, Math.ceil(filtered.length / pageSize));
  const index = Math.min(page, pages - 1);
  const manage = async (c: Clip, action: "rename" | "delete") => {
    if (busy) return;
    if (
      action === "delete" &&
      !(await ask(`Permanently delete ${c.name}? This cannot be undone.`, {
        title: "Delete clip",
        kind: "warning",
      }))
    )
      return;
    setBusy(true);
    setPlaying(null);
    setError("");
    try {
      await new Promise<void>((resolve) => window.setTimeout(resolve, 150));
      const dest = await api.clipManage(c.path, action, action === "rename" ? name : undefined);
      setFavorites((old) =>
        old.includes(canonKey(c.path))
          ? [...old.filter((x) => x !== canonKey(c.path)), ...(dest ? [canonKey(dest)] : [])]
          : old,
      );
      setRenaming(null);
      setRefresh((v) => v + 1);
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <section className="space-y-3">
      <div className="snow-card flex items-center gap-3 flex-wrap">
        <PixelIcon name="recorder" />
        <select
          aria-label="Clip folder"
          className="bg-zinc-950 p-2 flex-1 min-w-0"
          value={dir}
          onChange={(e) => setSelected(e.target.value)}
        >
          {options.map((d) => (
            <option key={d} value={d}>
              {d || "Default Videos folder"}
            </option>
          ))}
        </select>
        <button className="snow-action" onClick={() => setRefresh((v) => v + 1)}>
          Refresh
        </button>
        <button
          className="snow-action"
          onClick={async () => {
            try {
              await api.openFolder(dir || (await api.defaultDir("video")));
            } catch (e) {
              setError(String(e));
            }
          }}
        >
          Open folder
        </button>
      </div>
      <div className="snow-card flex flex-wrap gap-2 items-center">
        <input
          className="snow-search flex-1 min-w-32"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search clips…"
          aria-label="Search clips"
        />
        <select
          className="bg-zinc-800 p-2 text-sm"
          value={sort}
          onChange={(e) => setSort(e.target.value)}
          aria-label="Sort clips"
        >
          <option value="new">Newest</option>
          <option value="old">Oldest</option>
          <option value="name">Name</option>
          <option value="size">Largest</option>
        </select>
        <button className="snow-action" aria-pressed={favOnly} onClick={() => setFavOnly((v) => !v)}>
          {favOnly ? "★ Favorites" : "☆ All clips"}
        </button>
      </div>
      <p className="text-xs text-zinc-500">
        {filtered.length} of {clips.length} clips · Latest 200 MP4 files · Playback depends on Windows WebView
        codecs.
      </p>
      {error && (
        <p role="alert" className="snow-card text-red-400">
          {error}
        </p>
      )}
      {playing && (
        <div className="snow-card snow-clip-player space-y-2">
          <div className="snow-clip-player-title flex justify-between gap-2">
            <strong>{playing.name}</strong>
            <button className="snow-action" onClick={() => setPlaying(null)}>
              Close player
            </button>
          </div>
          <div className="snow-clip-player-media">
            <ClipMedia key={playing.path} path={playing.path} player />
          </div>
          <button
            className="snow-action"
            onClick={() => api.launch(playing.path).catch((e) => setError(String(e)))}
          >
            Open in external player ↗
          </button>
          <p className="text-xs opacity-65">For editable audio-track selection, use an external player.</p>
        </div>
      )}
      {renaming && (
        <div className="snow-card space-y-2">
          <label className="text-sm">
            Rename {renaming.name}
            <input
              autoFocus
              className="snow-search w-full"
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
          </label>
          <div className="flex gap-2">
            <button disabled={busy} className="snow-action" onClick={() => void manage(renaming, "rename")}>
              Save name
            </button>
            <button className="snow-action" onClick={() => setRenaming(null)}>
              Cancel
            </button>
          </div>
        </div>
      )}
      {loading ? (
        <p>Loading clips…</p>
      ) : filtered.length === 0 ? (
        <div className="snow-card">
          {clips.length ? "No matching clips." : "No clips in this folder yet."}
        </div>
      ) : (
        <div className="snow-clips-grid">
          {filtered.slice(index * pageSize, index * pageSize + pageSize).map((c) => (
            <article className="snow-card min-w-0 space-y-2" key={c.path}>
              <button className="block w-full" title={`Play ${c.name}`} onClick={() => setPlaying(c)}>
                {busy ? (
                  <div className="snow-clip-art">Updating library…</div>
                ) : playing?.path === c.path ? (
                  <div className="snow-clip-art">Playing above</div>
                ) : (
                  <ClipMedia path={c.path} />
                )}
              </button>
              <div className="flex items-center gap-2">
                <p className="truncate flex-1 text-sm font-medium" title={c.name}>
                  {c.name}
                </p>
                <button
                  className="snow-action"
                  aria-label={favorites.includes(canonKey(c.path)) ? "Remove favorite" : "Add favorite"}
                  onClick={() =>
                    setFavorites((old) =>
                      old.includes(canonKey(c.path))
                        ? old.filter((x) => x !== canonKey(c.path))
                        : [...old, canonKey(c.path)],
                    )
                  }
                >
                  {favorites.includes(canonKey(c.path)) ? "★" : "☆"}
                </button>
              </div>
              <p className="text-xs text-zinc-500">
                {(c.bytes / 1048576).toFixed(1)} MiB ·{" "}
                {c.modified ? new Date(c.modified * 1000).toLocaleString() : "Unknown date"}
              </p>
              <div className="flex flex-wrap gap-2">
                <button className="snow-action" onClick={() => setPlaying(c)}>
                  Play
                </button>
                <button
                  className="snow-action"
                  onClick={() => api.launch(c.path).catch((e) => setError(String(e)))}
                >
                  External ↗
                </button>
                <button
                  className="snow-action"
                  disabled={busy}
                  onClick={() => {
                    setPlaying(null);
                    setRenaming(c);
                    setName(c.name.replace(/\.mp4$/i, ""));
                  }}
                >
                  Rename
                </button>
                <button
                  className="snow-action text-red-400"
                  disabled={busy}
                  onClick={() => void manage(c, "delete")}
                >
                  Delete
                </button>
              </div>
            </article>
          ))}
        </div>
      )}
      {pages > 1 && (
        <div className="flex justify-center gap-3 items-center">
          <button disabled={index === 0} className="snow-action" onClick={() => setPage(index - 1)}>
            Previous
          </button>
          <span>
            {index + 1} / {pages}
          </span>
          <button disabled={index === pages - 1} className="snow-action" onClick={() => setPage(index + 1)}>
            Next
          </button>
        </div>
      )}
    </section>
  );
}
