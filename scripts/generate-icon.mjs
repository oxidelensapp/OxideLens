#!/usr/bin/env node
// Generates the OxideLens application icon without external dependencies.
// Usage: node scripts/generate-icon.mjs

import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";

const SIZE = 1024;
const OUTPUT = resolve(
  dirname(fileURLToPath(import.meta.url)),
  "../apps/desktop/src-tauri/icons/icon.png",
);

const crcTable = new Uint32Array(256);

for (let n = 0; n < 256; n += 1) {
  let c = n;
  for (let k = 0; k < 8; k += 1) {
    c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  }
  crcTable[n] = c >>> 0;
}

function crc32(buffer) {
  let crc = 0xffffffff;
  for (const byte of buffer) {
    crc = crcTable[(crc ^ byte) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, crc]);
}

function smoothstep(edge0, edge1, value) {
  const t = Math.min(1, Math.max(0, (value - edge0) / (edge1 - edge0)));
  return t * t * (3 - 2 * t);
}

const pixels = Buffer.alloc(SIZE * SIZE * 4);

for (let y = 0; y < SIZE; y += 1) {
  for (let x = 0; x < SIZE; x += 1) {
    const offset = (y * SIZE + x) * 4;
    const radius = 220;
    const dx = Math.max(radius - x, 0, x - (SIZE - radius));
    const dy = Math.max(radius - y, 0, y - (SIZE - radius));
    const inside = smoothstep(radius + 1, radius - 1, Math.hypot(dx, dy));

    if (inside <= 0) {
      continue;
    }

    const t = (x + y) / (2 * SIZE);
    let r = Math.round(61 + (123 - 61) * t);
    let g = Math.round(139 + (92 - 139) * t);
    let b = Math.round(253 + (255 - 253) * t);

    const distance = Math.hypot(x - SIZE / 2, y - SIZE / 2);
    const ring = smoothstep(360, 350, distance) * smoothstep(250, 260, distance);

    if (ring > 0) {
      r = Math.round(r + (255 - r) * ring);
      g = Math.round(g + (255 - g) * ring);
      b = Math.round(b + (255 - b) * ring);
    }

    pixels[offset] = r;
    pixels[offset + 1] = g;
    pixels[offset + 2] = b;
    pixels[offset + 3] = Math.round(255 * inside);
  }
}

const raw = Buffer.alloc((SIZE * 4 + 1) * SIZE);
for (let y = 0; y < SIZE; y += 1) {
  raw[y * (SIZE * 4 + 1)] = 0;
  pixels.copy(
    raw,
    y * (SIZE * 4 + 1) + 1,
    y * SIZE * 4,
    (y + 1) * SIZE * 4,
  );
}

const header = Buffer.alloc(13);
header.writeUInt32BE(SIZE, 0);
header.writeUInt32BE(SIZE, 4);
header[8] = 8;
header[9] = 6;
header[10] = 0;
header[11] = 0;
header[12] = 0;

const png = Buffer.concat([
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  chunk("IHDR", header),
  chunk("IDAT", deflateSync(raw, { level: 9 })),
  chunk("IEND", Buffer.alloc(0)),
]);

mkdirSync(dirname(OUTPUT), { recursive: true });
writeFileSync(OUTPUT, png);
console.log(`wrote ${OUTPUT} (${png.length} bytes)`);

if (process.platform === "darwin") {
  const ICNS = OUTPUT.replace(/\.png$/, ".icns");
  const workspace = mkdtempSync(join(tmpdir(), "oxidelens-icon-"));
  const iconset = join(workspace, "icon.iconset");

  mkdirSync(iconset);

  try {
    for (const size of [16, 32, 128, 256, 512]) {
      for (const scale of [1, 2]) {
        const pixels = size * scale;
        const suffix = scale === 1 ? "" : "@2x";

        execFileSync(
          "sips",
          [
            "-z",
            String(pixels),
            String(pixels),
            OUTPUT,
            "--out",
            join(iconset, `icon_${size}x${size}${suffix}.png`),
          ],
          { stdio: "ignore" },
        );
      }
    }

    execFileSync("iconutil", ["-c", "icns", iconset, "-o", ICNS], {
      stdio: "inherit",
    });
    console.log(`wrote ${ICNS}`);
  } finally {
    rmSync(workspace, { recursive: true, force: true });
  }
} else {
  console.warn("skipping .icns generation: requires macOS sips and iconutil");
}
