import { api } from "../lib/api";

/** A tile being dragged along the bar (all positions in px along the bar's axis). */
export type BarDrag = {
  id: string;
  el: HTMLElement;
  start: number;
  vertical: boolean;
  gap: number;
  moved: boolean;
  tiles: { id: string; el: HTMLElement; mid: number; size: number }[];
  from: number;
  target: number;
  frame: number;
  delta: number;
};

const DRAG_START_PX = 6;

/** Remove every transform left from a drag (after the new order is on screen). */
export function clearDragStyles() {
  document.querySelectorAll<HTMLElement>("[data-snow-widget]").forEach((el) => {
    el.style.transform = "";
    el.style.transition = "";
    el.style.zIndex = "";
    el.classList.remove("snow-tile-dragging");
  });
}

/**
 * Drag a tile along its group. The tile follows the mouse every frame (a transform, no React
 * re-render), the others slide aside, and the drop saves once with move_widget.
 * A press that doesn't move stays a normal click (opens the popup).
 */
export function startBarDrag(
  down: PointerEvent,
  el: HTMLElement,
  id: string,
  vertical: boolean,
  gap: number,
  ref: { current: BarDrag | null },
) {
  const axis = (e: { clientX: number; clientY: number }) => (vertical ? e.clientY : e.clientX);
  const d: BarDrag = {
    id,
    el,
    start: axis(down),
    vertical,
    gap,
    moved: false,
    tiles: [],
    from: 0,
    target: 0,
    frame: 0,
    delta: 0,
  };
  ref.current = d;

  const paint = () => {
    d.frame = 0;
    const me = d.tiles[d.from];
    const center = me.mid + d.delta;
    // Where it would land: after every other tile whose middle it has passed.
    let target = 0;
    d.tiles.forEach((t, i) => {
      if (i !== d.from && t.mid < center) target++;
    });
    d.target = target;
    const shift = me.size + d.gap;
    const move = (px: number) => (vertical ? `translateY(${px}px)` : `translateX(${px}px)`);
    d.tiles.forEach((t, i) => {
      if (i === d.from) {
        t.el.style.transform = `${move(d.delta)} scale(1.04)`;
        return;
      }
      const offset =
        d.from < target && i > d.from && i <= target
          ? -shift
          : target < d.from && i >= target && i < d.from
            ? shift
            : 0;
      t.el.style.transform = offset ? move(offset) : "";
    });
  };

  const onMove = (e: PointerEvent) => {
    d.delta = axis(e) - d.start;
    if (!d.moved) {
      if (Math.abs(d.delta) < DRAG_START_PX) return;
      d.moved = true;
      const group = el.parentElement!;
      d.tiles = Array.from(group.querySelectorAll<HTMLElement>(":scope > [data-snow-widget]")).map((t) => {
        const r = t.getBoundingClientRect();
        return {
          id: t.dataset.snowWidget!,
          el: t,
          mid: vertical ? r.top + r.height / 2 : r.left + r.width / 2,
          size: vertical ? r.height : r.width,
        };
      });
      d.from = d.tiles.findIndex((t) => t.id === id);
      d.target = d.from;
      if (d.from < 0) return finish(false);
      for (const t of d.tiles) t.el.style.transition = t.el === el ? "none" : "transform 120ms ease-out";
      el.style.zIndex = "5";
      el.classList.add("snow-tile-dragging");
    }
    if (!d.frame) d.frame = requestAnimationFrame(paint);
  };

  const finish = (drop: boolean) => {
    window.removeEventListener("pointermove", onMove);
    window.removeEventListener("pointerup", onUp);
    window.removeEventListener("pointercancel", onCancel);
    if (d.frame) cancelAnimationFrame(d.frame);
    ref.current = null;
    if (!d.moved) return;
    // The drag ended: swallow the click that follows so the popup doesn't open.
    window.addEventListener("click", (c) => c.stopPropagation(), { capture: true, once: true });
    if (drop && d.target !== d.from) {
      // Rest the tile in its new spot; the new order arrives right after and clears this.
      const before = d.tiles.slice(Math.min(d.from, d.target), Math.max(d.from, d.target) + 1);
      const span = before.filter((t) => t.id !== id).reduce((sum, t) => sum + t.size + d.gap, 0);
      const px = d.target > d.from ? span : -span;
      el.style.transition = "transform 120ms ease-out";
      el.style.transform = vertical ? `translateY(${px}px)` : `translateX(${px}px)`;
      void api.moveWidget(id, d.tiles[d.target].id).catch(clearDragStyles);
      window.setTimeout(clearDragStyles, 1500);
    } else clearDragStyles();
  };
  const onUp = () => finish(true);
  const onCancel = () => finish(false);
  window.addEventListener("pointermove", onMove);
  window.addEventListener("pointerup", onUp);
  window.addEventListener("pointercancel", onCancel);
}
