// Stray black specks of the path tracer: a sample that is not a number blackens its pixel for good, and
// drawing the traced image to the canvas spreads it over up to 2 x 2 pixels.

/**
 * Repairs black specks of at most 2 x 2 pixels among bright ones in place, from the mean of the pixels
 * around them. `traced` is the image before the photo faces were drawn, `final` the one after (RGBA,
 * same size): a speck is touched only when it is black in both, so the user's photo never changes.
 * @returns {number} specks repaired
 */
export function healSpecks(traced, final, width, height) {
  const at = (x, y) => (y * width + x) * 4;
  const sum = (d, i) => d[i] + d[i + 1] + d[i + 2];
  let healed = 0;
  for (let y = 1; y < height - 1; y++) {
    for (let x = 1; x < width - 1; x++) {
      if (sum(traced, at(x, y)) !== 0) continue;
      for (const [w, h] of [[1, 1], [2, 1], [1, 2], [2, 2]]) {
        if (x + w >= width || y + h >= height) continue;
        const speck = [], around = [];
        for (let v = y - 1; v <= y + h; v++) {
          for (let u = x - 1; u <= x + w; u++) {
            (u >= x && u < x + w && v >= y && v < y + h ? speck : around).push(at(u, v));
          }
        }
        if (speck.some((i) => sum(traced, i) !== 0 || sum(final, i) !== 0)) continue;
        if (around.some((i) => sum(traced, i) < 120)) continue;
        for (let c = 0; c < 3; c++) {
          const mean = Math.round(around.reduce((s, i) => s + traced[i + c], 0) / around.length);
          for (const i of speck) traced[i + c] = final[i + c] = mean;
        }
        healed++;
        break;
      }
    }
  }
  return healed;
}
