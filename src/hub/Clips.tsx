import { useEffect, useState } from "react";
import TrimBar from "./TrimBar";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { api } from "../lib/api";
import PixelIcon from "../widgets/common/PixelIcon";

type Clip = Awaited<ReturnType<typeof api.listClips>>[number];
type SortOrder = "new" | "old" | "name" | "size";

const CLIPS_PER_PAGE = 24;
const FAVORITES_KEY = "snow-clip-favorites";

/** Favorites are stored by a normalized path so `C:/x` and `\\?\C:\x` match. */
const favoriteKey = (path: string) =>
  path
    .replace(/^\\\\\?\\/, "")
    .replace(/\//g, "\\")
    .toLowerCase();

function loadFavorites(): string[] {
  try {
    const saved = JSON.parse(localStorage.getItem(FAVORITES_KEY) || "[]");
    return Array.isArray(saved) ? saved.filter((v) => typeof v === "string") : [];
  } catch {
    return [];
  }
}

const sizeText = (bytes: number) => `${(bytes / 1048576).toFixed(1)} MiB`;
const dateText = (modified: number) =>
  modified ? new Date(modified * 1000).toLocaleString() : "Unknown date";

function sortClips(clips: Clip[], order: SortOrder): Clip[] {
  const sorted = [...clips];
  switch (order) {
    case "old":
      return sorted.sort((a, b) => a.modified - b.modified);
    case "name":
      return sorted.sort((a, b) => a.name.localeCompare(b.name));
    case "size":
      return sorted.sort((a, b) => b.bytes - a.bytes);
    default:
      return sorted.sort((a, b) => b.modified - a.modified);
  }
}

/** A clip's thumbnail (first frames, muted) or, with `player`, the full video with controls. */
function ClipMedia({
  path,
  player = false,
  onVideo,
}: {
  path: string;
  player?: boolean;
  /** the player's video element, for the trim controls */
  onVideo?: (video: HTMLVideoElement | null) => void;
}) {
  const [src, setSrc] = useState("");
  const [failed, setFailed] = useState(false);
  useEffect(() => {
    let cancelled = false;
    setSrc("");
    setFailed(false);
    api
      .clipAccess(path)
      .then((allowedPath) => !cancelled && setSrc(convertFileSrc(allowedPath)))
      .catch(() => !cancelled && setFailed(true));
    return () => {
      cancelled = true;
    };
  }, [path]);

  if (failed)
    return (
      <div className="snow-clip-art flex-col gap-2">
        <PixelIcon name="recorder" size={32} />
        <span className="text-xs">
          {player ? "Playback unavailable — use External" : "Preview unavailable"}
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
      ref={onVideo}
      className="snow-clip-preview"
      src={src}
      controls={player}
      preload="metadata"
      muted={!player}
      playsInline
      onError={() => setFailed(true)}
      onLoadedMetadata={(e) => {
        // Show a frame from the start of the clip instead of a black first frame.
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

/** The clip library: browse, play, favorite, rename and delete saved clips. */
export default function Clips({ dirs }: { dirs: string[] }) {
  // Every Clipping widget can save to its own folder; "" means the default Videos folder.
  const folderList = JSON.stringify([...new Set(dirs.length ? dirs : [""])]);
  const folders = JSON.parse(folderList) as string[];
  const [chosenFolder, setChosenFolder] = useState("");
  const folder = folders.includes(chosenFolder) ? chosenFolder : folders[0];

  const [clips, setClips] = useState<Clip[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [reloadCount, setReloadCount] = useState(0);
  const [search, setSearch] = useState("");
  const [sortOrder, setSortOrder] = useState<SortOrder>("new");
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [pageIndex, setPageIndex] = useState(0);
  const [favorites, setFavorites] = useState<string[]>(loadFavorites);
  const [playing, setPlaying] = useState<Clip | null>(null);
  const [renaming, setRenaming] = useState<Clip | null>(null);
  const [newName, setNewName] = useState("");
  const [busy, setBusy] = useState(false);
  const [playerVideo, setPlayerVideo] = useState<HTMLVideoElement | null>(null);

  const reload = () => setReloadCount((n) => n + 1);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError("");
    setClips([]);
    setPlaying(null);
    setRenaming(null);
    setPageIndex(0);
    api
      .listClips(folder)
      .then((list) => !cancelled && setClips(list))
      .catch((e) => !cancelled && setError(String(e)))
      .finally(() => !cancelled && setLoading(false));
    return () => {
      cancelled = true;
    };
  }, [folder, reloadCount]);

  useEffect(() => {
    try {
      localStorage.setItem(FAVORITES_KEY, JSON.stringify(favorites));
    } catch {
      /* storage is optional */
    }
  }, [favorites]);

  useEffect(() => setPageIndex(0), [search, sortOrder, favoritesOnly]);

  const isFavorite = (clip: Clip) => favorites.includes(favoriteKey(clip.path));
  const toggleFavorite = (clip: Clip) => {
    const key = favoriteKey(clip.path);
    setFavorites((old) => (old.includes(key) ? old.filter((k) => k !== key) : [...old, key]));
  };

  const term = search.trim().toLowerCase();
  const visible = sortClips(
    clips.filter((clip) => clip.name.toLowerCase().includes(term) && (!favoritesOnly || isFavorite(clip))),
    sortOrder,
  );
  const pageCount = Math.max(1, Math.ceil(visible.length / CLIPS_PER_PAGE));
  const page = Math.min(pageIndex, pageCount - 1);
  const pageClips = visible.slice(page * CLIPS_PER_PAGE, (page + 1) * CLIPS_PER_PAGE);

  const openExternally = (clip: Clip) => api.launch(clip.path).catch((e) => setError(String(e)));

  const startRename = (clip: Clip) => {
    setPlaying(null);
    setRenaming(clip);
    setNewName(clip.name.replace(/\.mp4$/i, ""));
  };

  /** Rename or permanently delete a clip, keeping its favorite mark when renamed. */
  const manage = async (clip: Clip, action: "rename" | "delete") => {
    if (busy) return;
    if (
      action === "delete" &&
      !(await ask(`Permanently delete ${clip.name}? This cannot be undone.`, {
        title: "Delete clip",
        kind: "warning",
      }))
    )
      return;
    setBusy(true);
    setPlaying(null);
    setError("");
    try {
      // Let the video element release the file before Windows renames/deletes it.
      await new Promise<void>((resolve) => window.setTimeout(resolve, 150));
      const renamedPath = await api.clipManage(clip.path, action, action === "rename" ? newName : undefined);
      const oldKey = favoriteKey(clip.path);
      setFavorites((old) =>
        old.includes(oldKey)
          ? [...old.filter((k) => k !== oldKey), ...(renamedPath ? [favoriteKey(renamedPath)] : [])]
          : old,
      );
      setRenaming(null);
      reload();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-4">
      <section className="snow-card snow-toolbar">
        <div className="flex flex-wrap items-center gap-2">
          <span className="snow-toolbar-icon">
            <PixelIcon name="recorder" />
          </span>
          <select
            aria-label="Clip folder"
            className="snow-select min-w-0 flex-1"
            value={folder}
            onChange={(e) => setChosenFolder(e.target.value)}
          >
            {folders.map((d) => (
              <option key={d} value={d}>
                {d || "Default Videos folder"}
              </option>
            ))}
          </select>
          <button className="snow-button" onClick={reload}>
            Refresh
          </button>
          <button
            className="snow-button"
            onClick={async () => {
              try {
                await api.openFolder(folder || (await api.defaultDir("video")));
              } catch (e) {
                setError(String(e));
              }
            }}
          >
            Open folder
          </button>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <input
            className="snow-search min-w-32 flex-1"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Search clips…"
            aria-label="Search clips"
          />
          <select
            className="snow-select"
            value={sortOrder}
            onChange={(e) => setSortOrder(e.target.value as SortOrder)}
            aria-label="Sort clips"
          >
            <option value="new">Newest</option>
            <option value="old">Oldest</option>
            <option value="name">Name</option>
            <option value="size">Largest</option>
          </select>
          <button
            className="snow-button"
            aria-pressed={favoritesOnly}
            onClick={() => setFavoritesOnly((v) => !v)}
          >
            {favoritesOnly ? "★ Favorites" : "☆ All clips"}
          </button>
        </div>
        <p className="snow-hint">
          {visible.length} of {clips.length} clips · newest 200 MP4 / MKV files · playback uses the Windows
          video codecs
        </p>
      </section>

      {error && (
        <p role="alert" className="snow-card text-red-400">
          {error}
        </p>
      )}

      {playing && (
        <section className="snow-card snow-clip-player space-y-3">
          <div className="snow-clip-player-title flex justify-between gap-2">
            <strong>{playing.name}</strong>
            <div className="flex gap-2">
              <button className="snow-button" onClick={() => void openExternally(playing)}>
                Open externally ↗
              </button>
              <button className="snow-action" onClick={() => setPlaying(null)}>
                Close player
              </button>
            </div>
          </div>
          <div className="snow-clip-player-media">
            <ClipMedia key={playing.path} path={playing.path} player onVideo={setPlayerVideo} />
          </div>
          <TrimBar path={playing.path} video={playerVideo} onSaved={reload} />
          <p className="snow-hint">
            To pick between separate audio tracks, open the clip in an external player.
          </p>
        </section>
      )}

      {loading ? (
        <p className="snow-hint">Loading clips…</p>
      ) : visible.length === 0 ? (
        <div className="snow-card">
          {clips.length ? "No matching clips." : "No clips in this folder yet."}
        </div>
      ) : (
        <div className="snow-clips-grid">
          {pageClips.map((clip) => (
            <article className="snow-card min-w-0 space-y-2" key={clip.path}>
              <button className="block w-full" title={`Play ${clip.name}`} onClick={() => setPlaying(clip)}>
                {busy ? (
                  <div className="snow-clip-art">Updating library…</div>
                ) : playing?.path === clip.path ? (
                  <div className="snow-clip-art">Playing above</div>
                ) : (
                  <ClipMedia path={clip.path} />
                )}
              </button>

              {renaming?.path === clip.path ? (
                <form
                  className="flex flex-wrap gap-2"
                  onSubmit={(e) => {
                    e.preventDefault();
                    void manage(clip, "rename");
                  }}
                >
                  <input
                    autoFocus
                    aria-label={`New name for ${clip.name}`}
                    className="snow-search min-w-0 flex-1"
                    value={newName}
                    onChange={(e) => setNewName(e.target.value)}
                    onKeyDown={(e) => e.key === "Escape" && setRenaming(null)}
                  />
                  <button type="submit" disabled={busy || !newName.trim()} className="snow-action">
                    Save
                  </button>
                  <button type="button" className="snow-button" onClick={() => setRenaming(null)}>
                    Cancel
                  </button>
                </form>
              ) : (
                <div className="flex items-center gap-2">
                  <p className="flex-1 truncate text-sm font-medium" title={clip.name}>
                    {clip.name}
                  </p>
                  <button
                    className="snow-button snow-icon-button"
                    aria-label={isFavorite(clip) ? "Remove favorite" : "Add favorite"}
                    aria-pressed={isFavorite(clip)}
                    onClick={() => toggleFavorite(clip)}
                  >
                    {isFavorite(clip) ? "★" : "☆"}
                  </button>
                </div>
              )}

              <p className="snow-hint">
                {sizeText(clip.bytes)} · {dateText(clip.modified)}
              </p>
              <div className="flex flex-wrap gap-2">
                <button className="snow-action" onClick={() => setPlaying(clip)}>
                  Play
                </button>
                <button className="snow-button" onClick={() => void openExternally(clip)}>
                  External ↗
                </button>
                <button className="snow-button" disabled={busy} onClick={() => startRename(clip)}>
                  Rename
                </button>
                <button
                  className="snow-button snow-button-danger"
                  disabled={busy}
                  onClick={() => void manage(clip, "delete")}
                >
                  Delete
                </button>
              </div>
            </article>
          ))}
        </div>
      )}

      {pageCount > 1 && (
        <div className="flex items-center justify-center gap-3">
          <button disabled={page === 0} className="snow-button" onClick={() => setPageIndex(page - 1)}>
            Previous
          </button>
          <span>
            {page + 1} / {pageCount}
          </span>
          <button
            disabled={page === pageCount - 1}
            className="snow-button"
            onClick={() => setPageIndex(page + 1)}
          >
            Next
          </button>
        </div>
      )}
    </div>
  );
}
