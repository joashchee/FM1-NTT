// How the app's 640 x 480 picture fits the window: sharp at any size (nearest neighbour), and on a narrow screen its two halves one above the other.
// Pure arithmetic in device pixels, so the tests check it without a page.

/** The scale for a picture `w` x `h` in a box: whole numbers; on a touch screen at 2 and over, eighths, so a phone's width is used (every edge still on a device pixel). */
export function scale(w, h, boxW, boxH, touch) {
  const s = Math.min(boxW / w, boxH / h);
  if (s >= 2 && touch) return Math.floor(s * 8) / 8;
  if (s >= 1) return Math.floor(s);
  return Math.max(0.25, s);                          // smaller than the picture itself: it all has to show
}
/**
 * Which parts of the picture to show, each with its scale: `{ column, parts: [{ x, y, w, h, scale }] }`. `view` is the app's (web_view): 0 Standard, 1 Zoomed,
 * 2 something centred over the window, 3 all of it.
 */
export function crops(view, boxW, boxH, touch) {
  const whole = { x: 0, y: 0, w: 640, h: 480 }, one = (r) => ({ column: false, parts: [{ ...r, scale: scale(r.w, r.h, boxW, boxH, touch) }] });
  const all = one(whole);
  if (!touch || boxW >= boxH || view === 3) return all;
  if (view === 2) return one({ x: 96, y: 0, w: 448, h: 480 });      // the menus, the progress box and the splash are centred: x 100 to 540 at the most
  const screen = view === 1 ? { x: 0, y: 0, w: 480, h: 480 } : { x: 0, y: 0, w: 240, h: 240 }, panel = view === 1 ? { x: 480, y: 0, w: 160, h: 480 } : { x: 240, y: 0, w: 400, h: 480 };
  // the panel's text is the small part: the largest scale both halves fit at, then what height is left goes to the screen
  const b = scale(panel.w, screen.h + panel.h, boxW, boxH, touch), a = scale(screen.w, screen.h, boxW, boxH - Math.round(panel.h * b), touch);
  return b < all.parts[0].scale ? all : { column: true, parts: [{ ...screen, scale: a }, { ...panel, scale: b }] };
}
/** The canvas size of a part, in device pixels. */
export function scaleFor(p) { return { w: Math.max(1, Math.round(p.w * p.scale)), h: Math.max(1, Math.round(p.h * p.scale)) }; }
