// Original color themes and GPU/Canvas LUT palettes for Hamilton Grid.

export type ThemeId = "obsidian" | "blueprint" | "solaris" | "thermal";

export interface ThemePalette {
  id: ThemeId;
  name: string;
  bgHex: string;
  gridHex: string;
  bodyHex: string;
  headHex: string;
  tailHex: string;
  foodHex: string;
  obstacleHex: string;
  pickupHex: string;
  hazardHex: string;
  cycleLineHex: string;
  shortcutArcHex: string;
  // Normalized RGB float triples for WebGL2 uniforms
  bgRgb: [number, number, number];
  gridRgb: [number, number, number];
  bodyRgb: [number, number, number];
  headRgb: [number, number, number];
  tailRgb: [number, number, number];
  foodRgb: [number, number, number];
  obstacleRgb: [number, number, number];
  pickupRgb: [number, number, number];
  hazardRgb: [number, number, number];
}

function hexToRgbNorm(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  const n = parseInt(clean, 16);
  return [((n >> 16) & 255) / 255, ((n >> 8) & 255) / 255, (n & 255) / 255];
}

function makeTheme(
  id: ThemeId,
  name: string,
  bgHex: string,
  gridHex: string,
  bodyHex: string,
  headHex: string,
  tailHex: string,
  foodHex: string,
  obstacleHex: string,
  pickupHex: string,
  hazardHex: string,
  cycleLineHex: string,
  shortcutArcHex: string,
): ThemePalette {
  return {
    id,
    name,
    bgHex,
    gridHex,
    bodyHex,
    headHex,
    tailHex,
    foodHex,
    obstacleHex,
    pickupHex,
    hazardHex,
    cycleLineHex,
    shortcutArcHex,
    bgRgb: hexToRgbNorm(bgHex),
    gridRgb: hexToRgbNorm(gridHex),
    bodyRgb: hexToRgbNorm(bodyHex),
    headRgb: hexToRgbNorm(headHex),
    tailRgb: hexToRgbNorm(tailHex),
    foodRgb: hexToRgbNorm(foodHex),
    obstacleRgb: hexToRgbNorm(obstacleHex),
    pickupRgb: hexToRgbNorm(pickupHex),
    hazardRgb: hexToRgbNorm(hazardHex),
  };
}

export const THEMES: Record<ThemeId, ThemePalette> = {
  obsidian: makeTheme(
    "obsidian",
    "Obsidian Phosphor",
    "#0a0f17",
    "#172233",
    "#2ad1a3",
    "#f7f272",
    "#1e8ca8",
    "#ff4d6d",
    "#576278",
    "#6be6ff",
    "#ff922b",
    "rgba(104, 178, 255, 0.34)",
    "rgba(250, 204, 21, 0.85)",
  ),
  blueprint: makeTheme(
    "blueprint",
    "Blueprint Amber",
    "#091728",
    "#122b49",
    "#47c1ff",
    "#ffdd57",
    "#206fa8",
    "#ff5c5c",
    "#4b6484",
    "#7ef9c6",
    "#ff8c1a",
    "rgba(128, 205, 255, 0.38)",
    "rgba(255, 195, 64, 0.9)",
  ),
  solaris: makeTheme(
    "solaris",
    "Solaris Ivory",
    "#f5f2e9",
    "#dfd9ca",
    "#18796b",
    "#d9480f",
    "#2a9d8f",
    "#e63946",
    "#6b705c",
    "#0077b6",
    "#b5179e",
    "rgba(38, 70, 83, 0.28)",
    "rgba(217, 72, 15, 0.85)",
  ),
  thermal: makeTheme(
    "thermal",
    "Thermal Slate",
    "#111019",
    "#221f33",
    "#a855f7",
    "#fde047",
    "#6366f1",
    "#38bdf8",
    "#52526b",
    "#34d399",
    "#f43f5e",
    "rgba(167, 139, 250, 0.32)",
    "rgba(56, 189, 248, 0.88)",
  ),
};
