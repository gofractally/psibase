import * as T from "three";

// Five LEDs per row, seven rows per character.
const glyphs = {
  A: [14, 17, 17, 31, 17, 17, 17],
  E: [31, 16, 16, 30, 16, 16, 31],
  I: [31, 4, 4, 4, 4, 4, 31],
  N: [17, 25, 25, 21, 19, 19, 17],
  O: [14, 17, 17, 17, 17, 17, 14],
  P: [30, 17, 17, 30, 16, 16, 16],
  R: [30, 17, 17, 30, 20, 18, 17],
  T: [31, 4, 4, 4, 4, 4, 4],
  Y: [17, 17, 10, 4, 4, 4, 4],
  0: [14, 17, 17, 17, 17, 17, 14],
  1: [4, 12, 4, 4, 4, 4, 14],
  2: [14, 17, 1, 2, 4, 8, 31],
  3: [30, 1, 1, 14, 1, 1, 30],
  4: [2, 6, 10, 18, 31, 2, 2],
  5: [31, 16, 16, 30, 1, 1, 30],
  6: [14, 16, 16, 30, 17, 17, 14],
  7: [31, 1, 2, 4, 8, 8, 8],
  8: [14, 17, 17, 14, 17, 17, 14],
  9: [14, 17, 17, 15, 1, 1, 14],
};

export function createTrayDisplay(scene) {
  const canvas = document.createElement("canvas");
  canvas.width = 792;
  canvas.height = 96;
  const ctx = canvas.getContext("2d");
  const texture = new T.CanvasTexture(canvas);
  texture.colorSpace = T.SRGBColorSpace;
  const panel = new T.Mesh(
    new T.PlaneGeometry(7.26, 0.88),
    new T.MeshBasicMaterial({ map: texture, toneMapped: false }),
  );
  panel.position.set(0, -2.39, 6.966);
  scene.add(panel);

  function dot(path, col, row) {
    const x = 12 * (col + 1),
      y = 12 * (row + 1);
    path.moveTo(x + 5, y);
    path.arc(x, y, 5, 0, Math.PI * 2);
  }
  const matrix = new Path2D();
  for (let col = 0; col < 65; col++) for (let row = 0; row < 7; row++) dot(matrix, col, row);

  let last;
  function updateTrayDisplay(count, open) {
    const text = open ? "TRAY OPEN" : "IN TRAY  " + String(count).padStart(2, "0");
    if (text === last) return;
    last = text;
    const width = (char) => (char === " " ? 4 : 6);
    let col = (66 - Array.from(text, width).reduce((a, b) => a + b, 0)) / 2;
    const lit = new Path2D();
    for (const char of text) {
      glyphs[char]?.forEach((bits, row) => {
        for (let j = 0; j < 5; j++) if (bits & (16 >> j)) dot(lit, col + j, row);
      });
      col += width(char);
    }
    ctx.fillStyle = "#0c0c0f";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.fillStyle = open ? "#132729" : "#261c15";
    ctx.fill(matrix);
    ctx.save();
    ctx.shadowBlur = 9;
    ctx.shadowColor = open ? "#15ffc8" : "#ff7900";
    ctx.fillStyle = open ? "#abffe6" : "#ffe292";
    ctx.fill(lit);
    ctx.restore();
    texture.needsUpdate = true;
  }
  updateTrayDisplay(0, false);
  return updateTrayDisplay;
}
