/** Padding around the tile in free-floating mode (room for the glow). Docked tiles have none. */
export const PAD_FREE = 12;

export const MENU_SIZE = { w: 236, h: 226 };

export const DRAWER_W = 268;
const ROW_H = 42;
const MAX_ROWS_H = 336;

/** Popup height for a drawer holding `n` apps (header + list + footer). */
export function drawerHeight(n: number): number {
  const rows = n === 0 ? 64 : Math.min(n * ROW_H, MAX_ROWS_H);
  return 148 + rows;
}

export function listHeight(n: number): number {
  return n === 0 ? 64 : Math.min(n * ROW_H, MAX_ROWS_H);
}

export const ROW_HEIGHT = ROW_H;
