#!/usr/bin/env node
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";

const require = createRequire(import.meta.url);
let playwright;
try {
  playwright = await import("playwright");
} catch {
  playwright = require("/Users/aneeshkrishna/.local/share/dev-toolkit/npm/lib/node_modules/playwright/index.js");
}

const { chromium } = playwright;

const BASE_URL = process.env.HG_URL || "http://127.0.0.1:8787/";
const CAPTURES_DIR = process.env.HG_CAPTURES_DIR || path.resolve("docs/captures");
fs.mkdirSync(CAPTURES_DIR, { recursive: true });

async function launchBrowser() {
  const opts = {
    headless: true,
    args: ["--use-gl=angle", "--use-angle=swiftshader", "--enable-webgl"],
  };
  try {
    return await chromium.launch({ ...opts, executablePath: "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" });
  } catch {
    return await chromium.launch(opts);
  }
}

async function run() {
  const browser = await launchBrowser();
  const context = await browser.newContext({ viewport: { width: 1440, height: 920 } });
  const page = await context.newPage();

  const consoleErrors = [];
  const pageErrors = [];
  const failedUrls = [];
  page.on("console", (msg) => {
    if (msg.type() === "error") consoleErrors.push(msg.text());
  });
  page.on("pageerror", (err) => {
    pageErrors.push(err.message);
  });
  page.on("response", (resp) => {
    if (resp.status() >= 400) failedUrls.push(`${resp.status()} ${resp.url()}`);
  });

  await page.goto(BASE_URL, { waitUntil: "networkidle" });
  await page.waitForSelector("#hud-tick");

  // Wait for 1000x1000 showcase to advance steps in background worker (supports K/M suffix from formatCompact)
  await page.waitForFunction(() => {
    const el = document.getElementById("hud-tick");
    if (!el || !el.textContent) return false;
    const raw = el.textContent.replace(/,/g, "").trim();
    const mult = raw.endsWith("K") ? 1e3 : raw.endsWith("M") ? 1e6 : 1;
    const num = parseFloat(raw.replace(/[KM]$/, "")) * mult;
    return Number.isFinite(num) && num > 10;
  }, { timeout: 15000 });

  await page.screenshot({ path: path.join(CAPTURES_DIR, "01_1000x1000_showcase.png"), fullPage: false });

  // Zoom in and inspect hover readout + cycle/quadtree overlays
  await page.click("#btn-zoom-in");
  await page.click("#btn-zoom-in");
  await page.waitForTimeout(250);
  const stageBox = await page.locator("#overlay-canvas").boundingBox();
  if (stageBox) {
    await page.mouse.move(stageBox.x + stageBox.width * 0.45, stageBox.y + stageBox.height * 0.45);
    await page.waitForTimeout(150);
  }
  const hoverText = await page.locator("#cell-hover-readout").innerText();
  await page.screenshot({ path: path.join(CAPTURES_DIR, "02_zoomed_inspector.png"), fullPage: false });

  // Switch to playable 32x32 (starts safely paused for manual control), step, and measure input latency
  await page.selectOption("#sel-preset", "playable_32x32");
  await page.waitForTimeout(300);
  const tBefore = Number((await page.locator("#hud-tick").innerText()).replace(/,/g, ""));
  await page.click("#btn-step");
  await page.waitForFunction(
    (prev) => {
      const el = document.getElementById("hud-tick");
      if (!el || !el.textContent) return false;
      const cur = Number(el.textContent.replace(/,/g, ""));
      return Number.isFinite(cur) && cur > prev;
    },
    tBefore,
    { timeout: 5000 },
  );
  const tAfter = Number((await page.locator("#hud-tick").innerText()).replace(/,/g, ""));
  await page.keyboard.press("ArrowRight");
  await page.waitForTimeout(150);
  await page.keyboard.press("ArrowDown");
  await page.waitForTimeout(300);
  const policyAfterKey = await page.locator("#sel-policy").inputValue();
  const latencyText = await page.locator("#hud-latency").innerText();
  await page.screenshot({ path: path.join(CAPTURES_DIR, "03_32x32_manual_and_overlays.png"), fullPage: false });

  // Run in-browser parity & speed diagnostics + turn surgery + native topology probe
  await page.click("#btn-run-diag");
  await page.waitForFunction(() => {
    const el = document.getElementById("diag-output");
    return el && el.innerText.includes("RNG Chi2") && el.innerText.includes("Rust Parity");
  }, { timeout: 10000 });
  const diagText = await page.locator("#diag-output").innerText();

  await page.click("#btn-opt-turns");
  await page.click("#btn-lab-native");
  await page.waitForTimeout(300);
  const tournamentText = await page.locator("#tournament-out").innerText();
  const topoNativeText = await page.locator("#topology-lab-output").innerText();

  // Switch to Infinite Non-Finite Arena and capture
  await page.selectOption("#sel-preset", "infinite_arena");
  await page.waitForTimeout(450);
  const arenaText = await page.locator("#arena-hud-body").innerText();
  await page.screenshot({ path: path.join(CAPTURES_DIR, "04_infinite_arena_and_panels.png"), fullPage: false });

  // Verify invalid bounded 15x15 odd-by-odd cycle input shows clean error banner without crash
  await page.selectOption("#sel-topology", "bounded_wall");
  await page.selectOption("#sel-mode", "finite_standard");
  await page.selectOption("#sel-policy", "certified_shortcut");
  await page.fill("#inp-width", "15");
  await page.fill("#inp-height", "15");
  await page.click("#btn-apply-custom");
  await page.waitForTimeout(200);
  const bannerText = await page.locator("#status-banner").innerText();
  const bannerRejected = bannerText.includes("Rejected") && bannerText.includes("parity imbalance");

  // Verify REST endpoints served cleanly from Rust bridge
  const apiChecks = {};
  for (const ep of ["/api/status", "/api/analysis-summary", "/api/health-slo", "/metrics"]) {
    const r = await page.request.get(new URL(ep, BASE_URL).toString());
    apiChecks[ep] = r.status();
  }

  // Verify responsive mobile layout
  await page.setViewportSize({ width: 430, height: 860 });
  await page.waitForTimeout(250);
  await page.screenshot({ path: path.join(CAPTURES_DIR, "05_responsive_mobile.png"), fullPage: false });

  await browser.close();

  const summary = {
    passed: consoleErrors.length === 0 && pageErrors.length === 0 && tAfter > tBefore && policyAfterKey === "manual" && bannerRejected && Object.values(apiChecks).every((c) => c === 200),
    consoleErrors,
    pageErrors,
    failedUrls,
    pauseStepDelta: tAfter - tBefore,
    policyAfterKey,
    latencyText,
    hoverText,
    diagOk: diagText.includes("PASS") && !diagText.includes("FAIL"),
    tournamentText,
    topoNativeText,
    arenaOk: arenaText.includes("Chunk Coord"),
    invalidOddBanner: bannerText,
    apiChecks,
  };

  console.log(JSON.stringify(summary, null, 2));
  if (!summary.passed || !summary.diagOk) {
    process.exit(1);
  }
}

run().catch((err) => {
  console.error(err);
  process.exit(1);
});
