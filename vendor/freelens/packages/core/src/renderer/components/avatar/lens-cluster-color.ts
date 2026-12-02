/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

// The default cluster icon colour of Lens 2026.11. Lens seeds `randomColor` by
// David Merfield (CC0, https://github.com/davidmerfield/randomColor) with the
// catalog entity id and asks for the "dark" luminosity, so this file is the
// deterministic part of that generator: a string seed, the default hue range,
// and the dark saturation and brightness bands. It is kept local instead of
// adding the package back, because the fork replaced it for contrast reasons
// and only this one call pattern needs to match Lens.

interface ColorInfo {
  hueRange: [number, number];
  lowerBounds: [number, number][];
  saturationRange: [number, number];
}

const defineColor = (
  hueRange: [number, number],
  lowerBounds: [number, number][],
): ColorInfo => {
  const sMin = lowerBounds[0]?.[0] ?? 0;
  const sMax = lowerBounds[lowerBounds.length - 1]?.[0] ?? 0;

  return {
    hueRange,
    lowerBounds,
    saturationRange: [sMin, sMax],
  };
};

const colorDictionary: ColorInfo[] = [
  defineColor([-26, 18], [
    [20, 100],
    [30, 92],
    [40, 89],
    [50, 85],
    [60, 78],
    [70, 70],
    [80, 60],
    [90, 55],
    [100, 50],
  ]),
  defineColor([18, 46], [
    [20, 100],
    [30, 93],
    [40, 88],
    [50, 86],
    [60, 85],
    [70, 70],
    [100, 70],
  ]),
  defineColor([46, 62], [
    [25, 100],
    [40, 94],
    [50, 89],
    [60, 86],
    [70, 84],
    [80, 82],
    [90, 80],
    [100, 75],
  ]),
  defineColor([62, 178], [
    [30, 100],
    [40, 90],
    [50, 85],
    [60, 81],
    [70, 74],
    [80, 64],
    [90, 50],
    [100, 40],
  ]),
  defineColor([178, 257], [
    [20, 100],
    [30, 86],
    [40, 80],
    [50, 74],
    [60, 60],
    [70, 52],
    [80, 44],
    [90, 39],
    [100, 35],
  ]),
  defineColor([257, 282], [
    [20, 100],
    [30, 87],
    [40, 79],
    [50, 70],
    [60, 65],
    [70, 59],
    [80, 52],
    [90, 45],
    [100, 42],
  ]),
  defineColor([282, 334], [
    [20, 100],
    [30, 90],
    [40, 86],
    [60, 84],
    [80, 80],
    [90, 75],
    [100, 73],
  ]),
];

const colorInfoFor = (hue: number): ColorInfo => {
  const normalized = hue >= 334 && hue <= 360 ? hue - 360 : hue;
  const color = colorDictionary.find(
    ({ hueRange }) => normalized >= hueRange[0] && normalized <= hueRange[1],
  );

  // randomColor returns a string for an unknown hue; the default ranges cover
  // every hue, so the fallback is only a guard against a future edit.
  return color ?? colorDictionary[3]!;
};

const seededRandom = (seed: string) => {
  let state = 0;

  for (const character of seed) {
    state += character.charCodeAt(0);
  }

  return ([min = 0, max = 1]: [number, number]): number => {
    state = (state * 9301 + 49297) % 233280;

    return Math.floor(min + (state / 233280) * (max - min));
  };
};

const minimumBrightness = (hue: number, saturation: number): number => {
  const { lowerBounds } = colorInfoFor(hue);

  for (let index = 0; index < lowerBounds.length - 1; index++) {
    const [s1, v1] = lowerBounds[index]!;
    const [s2, v2] = lowerBounds[index + 1]!;

    if (saturation >= s1 && saturation <= s2) {
      const slope = (v2 - v1) / (s2 - s1);

      return slope * saturation + (v1 - slope * s1);
    }
  }

  return 0;
};

const hsvToHex = ([rawHue, saturation, brightness]: [number, number, number]): string => {
  let hue = rawHue;

  if (hue === 0) {
    hue = 1;
  }

  if (hue === 360) {
    hue = 359;
  }

  const h = hue / 360;
  const s = saturation / 100;
  const v = brightness / 100;
  const sextant = Math.floor(h * 6);
  const fraction = h * 6 - sextant;
  const p = v * (1 - s);
  const q = v * (1 - fraction * s);
  const t = v * (1 - (1 - fraction) * s);
  let rgb: [number, number, number] = [v, t, p];

  switch (sextant) {
    case 1:
      rgb = [q, v, p];
      break;
    case 2:
      rgb = [p, v, t];
      break;
    case 3:
      rgb = [p, q, v];
      break;
    case 4:
      rgb = [t, p, v];
      break;
    case 5:
      rgb = [v, p, q];
      break;
  }

  return `#${rgb
    .map((component) => Math.floor(component * 255).toString(16).padStart(2, "0"))
    .join("")}`;
};

/** The colour Lens gives the default icon of the cluster entity `seed`. */
export const lensClusterColor = (seed: string): string => {
  const randomWithin = seededRandom(seed);
  const hue = randomWithin([0, 360]);
  const { saturationRange } = colorInfoFor(hue);
  const saturation = randomWithin([saturationRange[1] - 10, saturationRange[1]]);
  const brightnessFloor = minimumBrightness(hue, saturation);
  const brightness = randomWithin([brightnessFloor, brightnessFloor + 20]);

  return hsvToHex([hue, saturation, brightness]);
};
