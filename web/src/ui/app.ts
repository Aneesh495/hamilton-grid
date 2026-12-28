// Main Hamilton Grid browser controller: Web Worker coordination, WebGL2 + Canvas2D
// viewport-culled rendering, input-to-visible frame latency tracking, pan/zoom, and HUD.

import { renderCoordinateRulerAndContours } from "../render/contour_heatmap.js";
import { renderZoomedCycleChevrons } from "../render/cycle_arrows.js";
import { renderCycleDecompositionOverlay } from "../render/cycle_decomposition.js";
import { renderQuadtreeBlockOverlay } from "../render/quadtree_hud.js";
import { renderShortcutRibbons } from "../render/shortcut_ribbon.js";
import { renderFallbackCanvas2D, renderVectorOverlay } from "../render/canvas_overlay.js";
import { MacroMinimap } from "../render/mipmap_renderer.js";
import { THEMES, ThemeId } from "../render/palette.js";
import { drawMicroDetails } from "../render/sprite_atlas.js";
import { WebGL2GridRenderer } from "../render/webgl_renderer.js";
import {
  CyclePattern,
  defaultConfig1000,
  Dir,
  GameMode,
  ObstaclePreset,
  PolicyKind,
  SimCheckpointJson,
  SimConfig,
  TopologyKind,
} from "../sim/types.js";
import { WorkerRequest, WorkerSnapshotPayload } from "../sim/worker.js";
import { ArenaHudPanel } from "./arena_hud.js";
import { FrameExchange } from "./frame_exchange.js";
import { SynthAudio } from "./audio.js";
import { FrameBudgetTracker } from "./benchmark_compare.js";
import { runInBrowserDiagnostics } from "./benchmark_panel.js";
import { CellInspectorHud } from "./cell_inspector_hud.js";
import { formatCompact, SparklineChart } from "./charts.js";
import { HeatmapLegendPanel } from "./heatmap_legend.js";
import { bindHelpModal, renderHelpContent } from "./help_modal.js";
import { CertificateInspector } from "./inspector.js";
import { ReplayTimeline } from "./replay_scrubber.js";
import { ScalingExplorerPanel } from "./scaling_explorer.js";
import { ShortcutHistogramPanel } from "./shortcuts_histogram.js";
import { TelemetryExportPanel } from "./telemetry_export_panel.js";
import { TopologyLabPanel } from "./topology_lab.js";
import { TournamentPanel } from "./tournament_panel.js";
import { NativeBridgeClient } from "./ws_client.js";

const STORAGE_CKPT_KEY = "hamilton_grid_autosave_v1";

export class HamiltonApp {
  private worker: Worker;
  private glRenderer: WebGL2GridRenderer | null = null;
  private readonly baseCanvas: HTMLCanvasElement;
  private readonly overlayCanvas: HTMLCanvasElement;
  private readonly minimap: MacroMinimap | null = null;
  private readonly timeline = new ReplayTimeline();
  private readonly wsClient: NativeBridgeClient;
  private pendingBookmarkAction = false;
  private readonly tpsChart = new SparklineChart(80);
  private readonly fpsChart = new SparklineChart(80);
  private readonly audio = new SynthAudio();
  private readonly inspector: CertificateInspector;
  private readonly topologyLab: TopologyLabPanel;
  private readonly heatmapLegend: HeatmapLegendPanel;
  private readonly arenaHud: ArenaHudPanel;
  private readonly scalingExplorer: ScalingExplorerPanel;
  private readonly tournamentPanel: TournamentPanel;
  private readonly cellInspector: CellInspectorHud;
  private readonly telemetryExporter: TelemetryExportPanel;
  private readonly frameBudget: FrameBudgetTracker;
  private readonly shortcutHist: ShortcutHistogramPanel;

  private config: SimConfig = defaultConfig1000();
  private themeId: ThemeId = "obsidian";
  private running = true;
  private stepsPerFrame = 250;
  private showHeatmap = true;
  private showCycle = true;
  private showShortcuts = true;
  private followHead = false;

  // Viewport bounds in world cell coordinates
  private viewMinX = 0;
  private viewMinY = 0;
  private viewMaxX = 1000;
  private viewMaxY = 1000;

  private isDragging = false;
  private dragLastX = 0;
  private dragLastY = 0;

  private latestSnap: WorkerSnapshotPayload | null = null;
  private readonly exchange = new FrameExchange();
  private lastFoodsEaten = 0;
  private lastTerminal: string | null = null;

  private fpsCounterFrames = 0;
  private fpsCounterSnapshots = 0;
  private fpsWindowStart = performance.now();
  private measuredFps = 0;
  private measuredSnapshotFps = 0;
  private lastDrawnRequestId: number | undefined;
  private lastUploadedRequestId: number | undefined;

  constructor() {
    this.baseCanvas = document.getElementById("grid-canvas") as HTMLCanvasElement;
    this.overlayCanvas = document.getElementById("overlay-canvas") as HTMLCanvasElement;
    this.glRenderer = WebGL2GridRenderer.create(this.baseCanvas);
    const mmCanvas = document.getElementById("minimap-canvas") as HTMLCanvasElement | null;
    if (mmCanvas) {
      this.minimap = new MacroMinimap(mmCanvas);
      mmCanvas.addEventListener("click", (ev) => {
        const rect = mmCanvas.getBoundingClientRect();
        const nx = (ev.clientX - rect.left) / Math.max(1, rect.width);
        const ny = (ev.clientY - rect.top) / Math.max(1, rect.height);
        const gw = this.config.width || 128;
        const gh = this.config.height || 128;
        const cx = nx * gw;
        const cy = ny * gh;
        const spanX = this.viewMaxX - this.viewMinX;
        const spanY = this.viewMaxY - this.viewMinY;
        this.followHead = false;
        this.viewMinX = cx - spanX * 0.5;
        this.viewMinY = cy - spanY * 0.5;
        this.viewMaxX = this.viewMinX + spanX;
        this.viewMaxY = this.viewMinY + spanY;
        this.clampViewport();
      });
    }

    const helpModal = document.getElementById("help-modal");
    const helpOpen = document.getElementById("btn-help");
    const helpClose = document.getElementById("btn-help-close");
    const helpBody = document.getElementById("help-modal-body");
    if (helpModal && helpOpen && helpClose && helpBody) {
      renderHelpContent(helpBody);
      bindHelpModal(helpModal, helpOpen, helpClose);
    }

    this.worker = new Worker(new URL("../sim/worker.js", import.meta.url), { type: "module" });
    this.worker.onmessage = (ev) => this.handleWorkerMessage(ev.data);
    this.wsClient = new NativeBridgeClient(
      (slice) => {
        this.showBanner(`Native slice tick=${slice.tick} len=${slice.length}`, false);
      },
      (msg, isErr) => this.showBanner(msg, isErr),
    );

    const drawerEl = document.getElementById("inspector-drawer") as HTMLElement;
    this.inspector = new CertificateInspector(drawerEl, {
      onLoadDenseTailReplay: (actionsPrefix) => this.loadDenseTailFromServer(actionsPrefix),
      onExportCheckpoint: () => this.postWorker({ type: "export_ckpt" }),
      onRestoreCheckpoint: (ckpt) => this.restoreCheckpoint(ckpt),
      onShowError: (msg) => this.showBanner(msg, true),
    });
    this.inspector.bindCheckpointControls();
    this.topologyLab = new TopologyLabPanel(drawerEl);
    this.heatmapLegend = new HeatmapLegendPanel(drawerEl, (hx, hy) => {
      const spanX = Math.min(80, Math.max(24, this.viewMaxX - this.viewMinX));
      const spanY = Math.min(80, Math.max(24, this.viewMaxY - this.viewMinY));
      this.followHead = false;
      this.viewMinX = hx - spanX * 0.5;
      this.viewMinY = hy - spanY * 0.5;
      this.viewMaxX = this.viewMinX + spanX;
      this.viewMaxY = this.viewMinY + spanY;
      this.clampViewport();
    });
    this.arenaHud = new ArenaHudPanel(drawerEl);
    this.scalingExplorer = new ScalingExplorerPanel(drawerEl);
    this.tournamentPanel = new TournamentPanel(drawerEl);
    this.cellInspector = new CellInspectorHud(drawerEl);
    this.telemetryExporter = new TelemetryExportPanel(drawerEl);
    this.frameBudget = new FrameBudgetTracker(drawerEl);
    this.shortcutHist = new ShortcutHistogramPanel(drawerEl);

    this.bindControls();
    this.resizeCanvases();
    window.addEventListener("resize", () => this.resizeCanvases());

    // Attempt clean auto-restore from localStorage if user reloaded mid-run
    if (!this.tryAutoRestoreFromStorage()) {
      this.applyPreset("lead_1000x1000");
    }
    void this.inspector.refreshNativeEvidence();
    requestAnimationFrame((ts) => this.frameLoop(ts));
  }

  private postWorker(req: WorkerRequest): void {
    this.worker.postMessage(req);
  }

  private handleWorkerMessage(data: WorkerSnapshotPayload | { type: string; ckpt?: SimCheckpointJson; requestId?: number | undefined }): void {
    if (data.type === "ckpt_restore_error") {
      if (!this.exchange.receive(data.requestId)) return;
      this.showBanner((data as { type: string; message: string }).message, true);
      return;
    }
    if (data.type === "ckpt_restored") {
      if (!this.exchange.isCurrent(data.requestId)) return;
      const restored = data as { type: string; config: SimConfig; tick: number };
      this.config = restored.config;
      this.syncControlsFromConfig();
      this.fitFullGrid();
      this.showBanner(`Restored checkpoint at tick ${restored.tick.toLocaleString()}.`, false);
      return;
    }
    if (data.type === "ckpt_exported") {
      const ckpt = (data as { type: string; ckpt: SimCheckpointJson | null }).ckpt;
      if (this.pendingBookmarkAction) {
        this.pendingBookmarkAction = false;
        if (ckpt) {
          this.timeline.addBookmark(`Snap #${this.timeline.list().length + 1}`, ckpt);
          const listEl = document.getElementById("timeline-bookmarks");
          if (listEl) {
            this.timeline.renderList(
              listEl,
              (bm) => this.restoreCheckpoint(bm.ckpt),
              (bm, alt) => {
                this.restoreCheckpoint({ ...bm.ckpt, config: { ...bm.ckpt.config, policy: alt } });
              },
            );
          }
        }
        return;
      }
      if (ckpt) {
        this.saveCheckpointFile(ckpt);
      } else {
        this.showBanner("Checkpoint export is supported on finite dense grids.", true);
      }
      return;
    }

    if (data.type === "snapshot") {
      const snap = data as WorkerSnapshotPayload;
      if (!this.exchange.receive(snap.requestId)) return;
      this.latestSnap = snap;
      const tel = snap.telemetry;

      if (tel.foodsEaten > this.lastFoodsEaten) {
        this.audio.playFood();
      }
      this.lastFoodsEaten = tel.foodsEaten;
      if (tel.terminal && tel.terminal !== this.lastTerminal) {
        if (tel.terminal === "victory_full_board") this.audio.playVictory();
        else this.audio.playCollision();
      }
      this.lastTerminal = tel.terminal;

      if (this.followHead) {
        const spanX = this.viewMaxX - this.viewMinX;
        const spanY = this.viewMaxY - this.viewMinY;
        this.viewMinX = tel.headX - spanX * 0.5;
        this.viewMinY = tel.headY - spanY * 0.5;
        this.viewMaxX = this.viewMinX + spanX;
        this.viewMaxY = this.viewMinY + spanY;
        this.clampViewport();
      }

      this.tpsChart.push(tel.tpsMeasured);
      this.fpsChart.push(this.measuredFps);
      this.updateHud(snap);
      this.inspector.updateCertificate(snap.cert, tel, snap.recentArcs);
      this.heatmapLegend.updateFromSnapshot(
        snap.viewX0,
        snap.viewY0,
        snap.gridW,
        snap.gridH,
        snap.heat,
        performance.now(),
      );
      this.arenaHud.update(tel, Number(this.config.seed & 0xffffffffn), this.config.mode);
      this.tournamentPanel.setLatestSnapshot(snap);
      this.cellInspector.render(snap);
      this.telemetryExporter.record(tel);
      this.frameBudget.observeFrame(performance.now(), tel.tpsMeasured);
      this.shortcutHist.observeArcs(snap.recentArcs, tel.tick, tel.length);
      void this.scalingExplorer;
    }
  }

  private frameLoop(ts: number): void {
    this.fpsCounterFrames += 1;

    // Render the acknowledged snapshot before dispatching another input.
    // The acknowledgement identifies a worker result, not arbitrary stale pixels.
    if (this.latestSnap) {
      this.drawFrame(this.latestSnap, ts * 0.001);
      const drawnId = this.latestSnap.requestId;
      if (drawnId !== undefined && drawnId !== this.lastDrawnRequestId) {
        this.fpsCounterSnapshots += 1;
        this.lastDrawnRequestId = drawnId;
      }
      if (this.exchange.observeDraw(this.latestSnap.inputAck, performance.now())) this.updateLatencyHud();
    }
    const elapsedFps = ts - this.fpsWindowStart;
    if (elapsedFps >= 400) {
      this.measuredFps = (this.fpsCounterFrames * 1000) / elapsedFps;
      this.measuredSnapshotFps = (this.fpsCounterSnapshots * 1000) / elapsedFps;
      this.fpsCounterFrames = 0;
      this.fpsCounterSnapshots = 0;
      this.fpsWindowStart = ts;
      this.updateFrameRateHud();
    }
    this.pumpWorker();

    requestAnimationFrame((nextTs) => this.frameLoop(nextTs));
  }

  private drawFrame(snap: WorkerSnapshotPayload, timeSec: number): void {
    const palette = THEMES[this.themeId];
    const cw = this.baseCanvas.width;
    const ch = this.baseCanvas.height;
    const gridW = this.config.mode === "infinite_arena" ? 0 : this.config.width;
    const gridH = this.config.mode === "infinite_arena" ? 0 : this.config.height;

    if (this.glRenderer) {
      // Accepted request IDs uniquely identify immutable transferred planes.
      // A RAF can redraw the same geometry (pan/zoom/animation) without
      // uploading megabytes of identical data. Untagged snapshots never reuse.
      if (snap.requestId === undefined || snap.requestId !== this.lastUploadedRequestId) {
        this.glRenderer.uploadGrid(snap.gridW, snap.gridH, snap.kinds, snap.heat);
        this.lastUploadedRequestId = snap.requestId;
      }
      this.glRenderer.render(
        cw,
        ch,
        gridW,
        gridH,
        snap.viewX0,
        snap.viewY0,
        this.viewMinX,
        this.viewMinY,
        this.viewMaxX,
        this.viewMaxY,
        this.showHeatmap,
        palette,
        timeSec,
      );
    } else {
      const ctx = this.baseCanvas.getContext("2d");
      if (ctx) {
        renderFallbackCanvas2D(
          ctx,
          cw,
          ch,
          gridW,
          gridH,
          snap.viewX0,
          snap.viewY0,
          snap.gridW,
          snap.gridH,
          snap.kinds,
          snap.heat,
          this.viewMinX,
          this.viewMinY,
          this.viewMaxX,
          this.viewMaxY,
          this.showHeatmap,
          palette,
        );
      }
    }

    const octx = this.overlayCanvas.getContext("2d");
    if (octx) {
      renderVectorOverlay(
        octx,
        cw,
        ch,
        gridW,
        this.viewMinX,
        this.viewMinY,
        this.viewMaxX,
        this.viewMaxY,
        this.showCycle,
        this.showShortcuts,
        snap.cycleSample,
        snap.recentArcs,
        palette,
      );
      renderCoordinateRulerAndContours(
        octx,
        cw,
        ch,
        gridW,
        gridH,
        this.viewMinX,
        this.viewMinY,
        this.viewMaxX,
        this.viewMaxY,
        palette,
      );
      if (this.showCycle && gridW > 0) {
        renderCycleDecompositionOverlay(
          octx,
          cw,
          ch,
          gridW,
          gridH,
          this.viewMinX,
          this.viewMinY,
          this.viewMaxX,
          this.viewMaxY,
          snap.telemetry.headX,
          snap.telemetry.headY,
          snap.telemetry.tailX,
          snap.telemetry.tailY,
          snap.telemetry.foodX,
          snap.telemetry.foodY,
          palette,
        );
        renderZoomedCycleChevrons(
          octx,
          cw,
          ch,
          gridW,
          snap.cycleSample,
          this.viewMinX,
          this.viewMinY,
          this.viewMaxX,
          this.viewMaxY,
          palette,
        );
      }
      if (this.showShortcuts && snap.recentArcs.length > 0) {
        renderShortcutRibbons(
          octx,
          cw,
          ch,
          snap.recentArcs,
          snap.telemetry.tick,
          snap.telemetry.headX,
          snap.telemetry.headY,
          snap.telemetry.tailX,
          snap.telemetry.tailY,
          this.viewMinX,
          this.viewMinY,
          this.viewMaxX,
          this.viewMaxY,
          palette,
        );
      }
      renderQuadtreeBlockOverlay(
        octx,
        cw,
        ch,
        gridW,
        gridH,
        snap.viewX0,
        snap.viewY0,
        snap.gridW,
        snap.gridH,
        snap.kinds,
        this.viewMinX,
        this.viewMinY,
        this.viewMaxX,
        this.viewMaxY,
        palette,
      );
      drawMicroDetails(
        octx,
        cw,
        ch,
        this.viewMinX,
        this.viewMinY,
        this.viewMaxX,
        this.viewMaxY,
        snap.telemetry.headX,
        snap.telemetry.headY,
        snap.telemetry.dir,
        snap.telemetry.foodX,
        snap.telemetry.foodY,
        timeSec,
        palette,
      );
    }

    if (this.minimap) {
      this.minimap.render(
        gridW,
        gridH,
        snap.viewX0,
        snap.viewY0,
        snap.gridW,
        snap.gridH,
        snap.kinds,
        snap.heat,
        this.viewMinX,
        this.viewMinY,
        this.viewMaxX,
        this.viewMaxY,
        this.showHeatmap,
        palette,
        snap.requestId,
      );
    }
  }

  private updateFrameRateHud(): void {
    setText("hud-fps", `${this.measuredFps.toFixed(1)} FPS`);
    setText("hud-snapshot-fps", `${this.measuredSnapshotFps.toFixed(1)} snapshots/s`);
  }

  private resetFrameMetrics(): void {
    this.lastDrawnRequestId = undefined;
    this.lastUploadedRequestId = undefined;
    this.fpsCounterFrames = 0;
    this.fpsCounterSnapshots = 0;
    this.fpsWindowStart = performance.now();
    this.measuredFps = 0;
    this.measuredSnapshotFps = 0;
    this.updateFrameRateHud();
  }

  private updateHud(snap: WorkerSnapshotPayload): void {
    const tel = snap.telemetry;
    setText("hud-tick", formatCompact(tel.tick));
    setText("hud-length", `${tel.length.toLocaleString()}${tel.maxCells > 0 ? " / " + tel.maxCells.toLocaleString() : ""}`);
    setText("hud-occ", tel.maxCells > 0 ? `${tel.occupancyPct.toFixed(2)}%` : "unbounded");
    setText("hud-food", tel.foodsEaten.toLocaleString());
    setText("hud-shortcuts", tel.shortcutsTaken.toLocaleString());
    setText("hud-resets", `${tel.resets} / ${tel.deaths}`);
    setText("hud-tps", `${formatCompact(tel.tpsMeasured)}/s`);
    this.updateFrameRateHud();
    this.updateLatencyHud();
    setText("hud-status", tel.terminal ? tel.terminal.toUpperCase() : this.running ? "RUNNING" : "PAUSED");

    const tpsCanvas = document.getElementById("chart-tps") as HTMLCanvasElement | null;
    const fpsCanvas = document.getElementById("chart-fps") as HTMLCanvasElement | null;
    if (tpsCanvas) this.tpsChart.draw(tpsCanvas, "#38bdf8", "rgba(56, 189, 248, 0.16)", "TPS");
    if (fpsCanvas) this.fpsChart.draw(fpsCanvas, "#34d399", "rgba(52, 211, 153, 0.16)", "FPS");
  }

  private resizeCanvases(): void {
    const stage = document.getElementById("canvas-stage");
    if (!stage) return;
    const rect = stage.getBoundingClientRect();
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.max(320, Math.floor(rect.width * dpr));
    const h = Math.max(320, Math.floor(rect.height * dpr));
    this.baseCanvas.width = w;
    this.baseCanvas.height = h;
    this.overlayCanvas.width = w;
    this.overlayCanvas.height = h;
  }

  private fitFullGrid(): void {
    if (this.config.mode === "infinite_arena") {
      const hx = this.latestSnap?.telemetry.headX ?? 0;
      const hy = this.latestSnap?.telemetry.headY ?? 0;
      this.viewMinX = hx - 48;
      this.viewMinY = hy - 48;
      this.viewMaxX = hx + 48;
      this.viewMaxY = hy + 48;
      return;
    }
    this.viewMinX = 0;
    this.viewMinY = 0;
    this.viewMaxX = this.config.width;
    this.viewMaxY = this.config.height;
  }

  private clampViewport(): void {
    if (this.config.mode === "infinite_arena") return;
    const spanX = Math.min(this.config.width, Math.max(8, this.viewMaxX - this.viewMinX));
    const spanY = Math.min(this.config.height, Math.max(8, this.viewMaxY - this.viewMinY));
    this.viewMinX = Math.max(-4, Math.min(this.config.width - spanX + 4, this.viewMinX));
    this.viewMinY = Math.max(-4, Math.min(this.config.height - spanY + 4, this.viewMinY));
    this.viewMaxX = this.viewMinX + spanX;
    this.viewMaxY = this.viewMinY + spanY;
  }

  private zoomAt(normX: number, normY: number, factor: number): void {
    const curW = this.viewMaxX - this.viewMinX;
    const curH = this.viewMaxY - this.viewMinY;
    const maxSpan = this.config.mode === "infinite_arena" ? 512 : Math.max(this.config.width, this.config.height);
    const nextW = Math.max(8, Math.min(maxSpan, curW * factor));
    const nextH = Math.max(8, Math.min(maxSpan, curH * factor));
    const anchorX = this.viewMinX + normX * curW;
    const anchorY = this.viewMinY + normY * curH;
    this.viewMinX = anchorX - normX * nextW;
    this.viewMinY = anchorY - normY * nextH;
    this.viewMaxX = this.viewMinX + nextW;
    this.viewMaxY = this.viewMinY + nextH;
    this.clampViewport();
  }

  private applyPreset(preset: string): void {
    const base = defaultConfig1000();
    switch (preset) {
      case "lead_1000x1000":
        this.config = base;
        this.stepsPerFrame = 800;
        break;
      case "playable_32x32":
        this.config = {
          ...base,
          width: 32,
          height: 32,
          policy: "manual",
          cyclePattern: "block_quad_itai",
        };
        this.stepsPerFrame = 1;
        this.running = false;
        setText("btn-play-pause", "Resume");
        break;
      case "certified_64x64":
        this.config = {
          ...base,
          width: 64,
          height: 64,
          policy: "certified_shortcut",
          cyclePattern: "block_quad_itai",
        };
        this.stepsPerFrame = 4;
        break;
      case "endless_rerun_32x32":
        this.config = {
          ...base,
          width: 32,
          height: 32,
          mode: "endless_rerun",
          policy: "certified_shortcut",
        };
        this.stepsPerFrame = 6;
        break;
      case "no_growth_32x32":
        this.config = {
          ...base,
          width: 32,
          height: 32,
          mode: "endless_no_growth",
          growthPerFood: 0,
          initialLength: 12,
          nonGrowthPickupCount: 6,
          policy: "certified_shortcut",
        };
        this.stepsPerFrame = 2;
        break;
      case "token_avoid_32x32":
        this.config = {
          ...base,
          width: 32,
          height: 32,
          mode: "total_token_avoid",
          growthPerFood: 0,
          initialLength: 10,
          hazardTokenCount: 28,
          policy: "token_avoid_certified",
        };
        this.stepsPerFrame = 2;
        break;
      case "odd_blocked_15x15":
        this.config = {
          ...base,
          width: 15,
          height: 15,
          topology: "blocked_graph",
          obstaclePreset: "symmetric_pillars",
          policy: "tail_safe_astar",
        };
        this.stepsPerFrame = 1;
        break;
      case "infinite_arena":
        this.config = {
          ...base,
          width: 0,
          height: 0,
          topology: "infinite_chunked",
          mode: "infinite_arena",
          obstaclePreset: "deterministic_sparse",
          obstacleDensityBps: 250,
          policy: "tail_safe_astar",
        };
        this.stepsPerFrame = 2;
        this.followHead = true;
        break;
    }
    this.syncControlsFromConfig();
    this.restartSimulation();
  }

  private restartSimulation(): void {
    const requestId = this.exchange.beginLifecycle();
    this.latestSnap = null;
    this.resetFrameMetrics();
    this.updateLatencyHud();
    this.tpsChart.clear();
    this.fpsChart.clear();
    this.lastFoodsEaten = 0;
    this.lastTerminal = null;
    this.fitFullGrid();
    this.postWorker({ type: "init", config: this.config, requestId });
  }

  private bindControls(): void {
    const presetSel = document.getElementById("sel-preset") as HTMLSelectElement;
    const policySel = document.getElementById("sel-policy") as HTMLSelectElement;
    const patternSel = document.getElementById("sel-pattern") as HTMLSelectElement;
    const themeSel = document.getElementById("sel-theme") as HTMLSelectElement;
    const speedSlider = document.getElementById("range-speed") as HTMLInputElement;

    presetSel?.addEventListener("change", () => this.applyPreset(presetSel.value));
    policySel?.addEventListener("change", () => {
      this.config.policy = policySel.value as PolicyKind;
      this.postWorker({ type: "set_policy", policy: this.config.policy });
    });
    patternSel?.addEventListener("change", () => {
      this.config.cyclePattern = patternSel.value as CyclePattern;
      this.restartSimulation();
    });
    themeSel?.addEventListener("change", () => {
      this.themeId = themeSel.value as ThemeId;
    });
    speedSlider?.addEventListener("input", () => {
      const exp = parseFloat(speedSlider.value);
      this.stepsPerFrame = Math.max(1, Math.round(Math.pow(10, exp)));
      setText("lbl-speed", `${this.stepsPerFrame.toLocaleString()} steps/frame`);
    });

    document.getElementById("btn-apply-custom")?.addEventListener("click", () => {
      const wVal = Number((document.getElementById("inp-width") as HTMLInputElement).value);
      const hVal = Number((document.getElementById("inp-height") as HTMLInputElement).value);
      const seedText = (document.getElementById("inp-seed") as HTMLInputElement).value.trim();
      const topoVal = (document.getElementById("sel-topology") as HTMLSelectElement).value as TopologyKind;
      const modeVal = (document.getElementById("sel-mode") as HTMLSelectElement).value as GameMode;
      const obsVal = (document.getElementById("sel-obstacle") as HTMLSelectElement).value as ObstaclePreset;

      if (modeVal !== "infinite_arena" && (!Number.isInteger(wVal) || !Number.isInteger(hVal) || wVal < 2 || hVal < 2 || wVal > 2000 || hVal > 2000)) {
        this.showBanner("Invalid grid dimensions: width and height must be integers in [2, 2000].", true);
        return;
      }
      const selectedPolicy = (document.getElementById("sel-policy") as HTMLSelectElement).value as PolicyKind;
      if (
        modeVal !== "infinite_arena" &&
        topoVal === "bounded_wall" &&
        wVal % 2 === 1 &&
        hVal % 2 === 1 &&
        (selectedPolicy === "certified_shortcut" ||
          selectedPolicy === "pure_cycle" ||
          (selectedPolicy === "token_avoid_certified" && modeVal !== "total_token_avoid"))
      ) {
        this.showBanner(
          `Rejected: bounded ${wVal}x${hVal} odd-by-odd grid has bipartite parity imbalance (${Math.ceil((wVal * hVal) / 2)}E vs ${Math.floor((wVal * hVal) / 2)}O) and admits no Hamiltonian cycle. Use Torus Wrap, Blocked Graph (A*), or even dimensions.`,
          true,
        );
        return;
      }
      let seedBig: bigint;
      try {
        seedBig = BigInt(seedText || "20261213");
        if (seedBig < 0n) throw new Error("negative seed");
      } catch {
        this.showBanner("Invalid seed: enter a non-negative integer.", true);
        return;
      }
      this.config = {
        ...this.config,
        width: modeVal === "infinite_arena" ? 0 : wVal,
        height: modeVal === "infinite_arena" ? 0 : hVal,
        topology: modeVal === "infinite_arena" ? "infinite_chunked" : topoVal,
        mode: modeVal,
        obstaclePreset: obsVal,
        seed: seedBig,
        growthPerFood: modeVal === "endless_no_growth" || modeVal === "total_token_avoid" ? 0 : 1,
      };
      this.showBanner("Configuration applied cleanly.", false);
      this.restartSimulation();
    });

    document.getElementById("btn-play-pause")?.addEventListener("click", () => {
      this.running = !this.running;
      setText("btn-play-pause", this.running ? "Pause" : "Resume");
    });
    document.getElementById("btn-step")?.addEventListener("click", () => {
      this.running = false;
      setText("btn-play-pause", "Resume");
      this.exchange.queueInput(performance.now());
      this.updateLatencyHud();
    });
    document.getElementById("btn-reset")?.addEventListener("click", () => this.restartSimulation());
    document.getElementById("btn-fit")?.addEventListener("click", () => {
      this.followHead = false;
      this.fitFullGrid();
    });
    document.getElementById("btn-zoom-in")?.addEventListener("click", () => this.zoomAt(0.5, 0.5, 0.5));
    document.getElementById("btn-zoom-out")?.addEventListener("click", () => this.zoomAt(0.5, 0.5, 2.0));
    document.getElementById("chk-heatmap")?.addEventListener("change", (e) => {
      this.showHeatmap = (e.target as HTMLInputElement).checked;
    });
    document.getElementById("chk-cycle")?.addEventListener("change", (e) => {
      this.showCycle = (e.target as HTMLInputElement).checked;
    });
    document.getElementById("chk-shortcuts")?.addEventListener("change", (e) => {
      this.showShortcuts = (e.target as HTMLInputElement).checked;
    });
    document.getElementById("chk-follow")?.addEventListener("change", (e) => {
      this.followHead = (e.target as HTMLInputElement).checked;
    });
    document.getElementById("btn-audio")?.addEventListener("click", () => {
      const on = this.audio.toggle();
      setText("btn-audio", on ? "Audio: On" : "Audio: Off");
    });
    document.getElementById("btn-bookmark")?.addEventListener("click", () => {
      this.pendingBookmarkAction = true;
      this.postWorker({ type: "export_ckpt" });
    });
    document.getElementById("btn-run-diag")?.addEventListener("click", async () => {
      const outEl = document.getElementById("diag-output");
      if (outEl) outEl.textContent = "Running in-browser diagnostics...";
      const res = await runInBrowserDiagnostics();
      if (outEl) {
        const parityStr =
          res.rustParityOk === null
            ? "Offline (no server)"
            : res.rustParityOk
              ? "PASS"
              : "FAIL";
        outEl.innerHTML = `
          <div><b>RNG Chi2:</b> ${res.rngChiSquared.toFixed(1)} (${res.rngPassed ? "PASS" : "FAIL"})</div>
          <div><b>Oracle Audit:</b> ${res.oracleAuditSteps} ticks (${res.oraclePassed ? "PASS" : "FAIL"})</div>
          <div><b>16x16 Batch Fill:</b> ${res.batchFill16x16Ticks.toLocaleString()} equiv ticks</div>
          <div><b>5x5 Parity Solver:</b> ${res.odd5x5Solvability}</div>
          <div><b>32x32 TPS:</b> ${formatCompact(res.sim32x32RawTps)}/s</div>
          <div><b>1000x1000 TPS:</b> ${formatCompact(res.sim1000x1000RawTps)}/s</div>
          <div><b>Rust Parity:</b> ${parityStr}</div>
          <div class="muted">${res.rustParityDetail}</div>
        `;
      }
    });
    void this.wsClient.connected;

    // On-screen D-pad controls
    for (const [id, dir] of [
      ["dpad-up", Dir.Up],
      ["dpad-right", Dir.Right],
      ["dpad-down", Dir.Down],
      ["dpad-left", Dir.Left],
    ] as const) {
      document.getElementById(id)?.addEventListener("click", () => this.triggerManualDir(dir));
    }

    // Keyboard input + input-to-visible-frame latency probe
    window.addEventListener("keydown", (ev) => {
      const tag = (ev.target as HTMLElement | null)?.tagName ?? "";
      if (tag === "INPUT" || tag === "SELECT") return;
      switch (ev.key) {
        case "ArrowUp":
        case "w":
        case "W":
          ev.preventDefault();
          this.triggerManualDir(Dir.Up);
          break;
        case "ArrowRight":
        case "d":
        case "D":
          ev.preventDefault();
          this.triggerManualDir(Dir.Right);
          break;
        case "ArrowDown":
        case "s":
        case "S":
          ev.preventDefault();
          this.triggerManualDir(Dir.Down);
          break;
        case "ArrowLeft":
        case "a":
        case "A":
          ev.preventDefault();
          this.triggerManualDir(Dir.Left);
          break;
        case " ":
          ev.preventDefault();
          this.running = !this.running;
          setText("btn-play-pause", this.running ? "Pause" : "Resume");
          break;
        case "h":
        case "H":
          this.showHeatmap = !this.showHeatmap;
          break;
        case "c":
        case "C":
          this.showCycle = !this.showCycle;
          break;
        case "r":
        case "R":
          this.restartSimulation();
          break;
        case "f":
        case "F":
          this.followHead = false;
          this.fitFullGrid();
          break;
      }
    });

    this.overlayCanvas.addEventListener("mousemove", (ev) => {
      const rect = this.overlayCanvas.getBoundingClientRect();
      this.cellInspector.updateHoverFromMouse(
        ev.clientX,
        ev.clientY,
        rect,
        this.viewMinX,
        this.viewMinY,
        this.viewMaxX,
        this.viewMaxY,
        this.latestSnap,
      );
    });
    this.overlayCanvas.addEventListener("mouseleave", () => this.cellInspector.clearHover());

    // Mouse wheel zoom & drag pan
    this.overlayCanvas.addEventListener(
      "wheel",
      (ev) => {
        ev.preventDefault();
        const rect = this.overlayCanvas.getBoundingClientRect();
        const nx = (ev.clientX - rect.left) / Math.max(1, rect.width);
        const ny = (ev.clientY - rect.top) / Math.max(1, rect.height);
        this.zoomAt(nx, ny, ev.deltaY > 0 ? 1.25 : 0.8);
      },
      { passive: false },
    );
    this.overlayCanvas.addEventListener("mousedown", (ev) => {
      this.isDragging = true;
      this.dragLastX = ev.clientX;
      this.dragLastY = ev.clientY;
    });
    window.addEventListener("mousemove", (ev) => {
      if (!this.isDragging) return;
      const rect = this.overlayCanvas.getBoundingClientRect();
      const dxPx = ev.clientX - this.dragLastX;
      const dyPx = ev.clientY - this.dragLastY;
      this.dragLastX = ev.clientX;
      this.dragLastY = ev.clientY;
      const spanX = this.viewMaxX - this.viewMinX;
      const spanY = this.viewMaxY - this.viewMinY;
      this.viewMinX -= (dxPx / Math.max(1, rect.width)) * spanX;
      this.viewMinY -= (dyPx / Math.max(1, rect.height)) * spanY;
      this.viewMaxX = this.viewMinX + spanX;
      this.viewMaxY = this.viewMinY + spanY;
      this.clampViewport();
    });
    window.addEventListener("mouseup", () => {
      this.isDragging = false;
    });

    // Auto-save checkpoint periodically before page unload if small/medium grid
    window.addEventListener("beforeunload", () => {
      if (this.config.width > 0 && this.config.width <= 128) {
        this.postWorker({ type: "export_ckpt" });
      }
    });
  }

  private triggerManualDir(d: Dir): void {
    this.exchange.queueInput(performance.now(), d);
    this.updateLatencyHud();
    if (this.config.policy !== "manual") {
      this.config.policy = "manual";
      const policySel = document.getElementById("sel-policy") as HTMLSelectElement | null;
      if (policySel) policySel.value = "manual";
      this.postWorker({ type: "set_policy", policy: "manual" });
    }
  }

  private updateLatencyHud(): void {
    const sample = this.exchange.latencyMs;
    const status = this.exchange.status;
    setText("hud-latency", sample !== null ? `${sample.toFixed(2)} ms`
      : status === "idle" ? "Not measured" : status === "no_step" ? "No step" : status);
  }

  private pumpWorker(): void {
    // One step/snapshot pair at most. Do not enqueue automatic steps while
    // the worker still owes the preceding snapshot (or lifecycle result).
    const requestId = this.exchange.reserve();
    if (requestId === null) return;
    const input = this.exchange.takeInput();
    if (this.running || input) {
      this.postWorker({
        type: "step",
        count: input ? 1 : this.stepsPerFrame,
        dir: input?.dir,
        ...(input ? { inputSeq: input.seq } : {}),
      });
    }
    const fullGrid =
      this.config.mode !== "infinite_arena" &&
      this.config.width > 0 &&
      this.config.width <= 1000 &&
      this.viewMaxX - this.viewMinX > 64;
    const x0 = Math.floor(this.viewMinX) - 2;
    const y0 = Math.floor(this.viewMinY) - 2;
    const vw = Math.min(1000, Math.ceil(this.viewMaxX - this.viewMinX) + 4);
    const vh = Math.min(1000, Math.ceil(this.viewMaxY - this.viewMinY) + 4);
    this.postWorker({
      type: "snapshot_request",
      requestId,
      x0,
      y0,
      vw: Math.max(16, vw),
      vh: Math.max(16, vh),
      fullGrid,
    });
  }

  private syncControlsFromConfig(): void {
    this.topologyLab.syncWithConfig(this.config);
    (document.getElementById("inp-width") as HTMLInputElement).value = String(this.config.width);
    (document.getElementById("inp-height") as HTMLInputElement).value = String(this.config.height);
    (document.getElementById("inp-seed") as HTMLInputElement).value = this.config.seed.toString();
    (document.getElementById("sel-policy") as HTMLSelectElement).value = this.config.policy;
    (document.getElementById("sel-pattern") as HTMLSelectElement).value = this.config.cyclePattern;
    (document.getElementById("sel-topology") as HTMLSelectElement).value = this.config.topology;
    (document.getElementById("sel-mode") as HTMLSelectElement).value = this.config.mode;
    (document.getElementById("sel-obstacle") as HTMLSelectElement).value = this.config.obstaclePreset;
    setText("lbl-speed", `${this.stepsPerFrame.toLocaleString()} steps/frame`);
  }

  private saveCheckpointFile(ckpt: SimCheckpointJson): void {
    const jsonStr = JSON.stringify(ckpt, null, 2);
    try {
      if (ckpt.config.width <= 128) {
        localStorage.setItem(STORAGE_CKPT_KEY, jsonStr);
      }
    } catch {
      // Ignore storage quota issues on huge boards
    }
    const blob = new Blob([jsonStr], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `hamilton-ckpt-${ckpt.config.width}x${ckpt.config.height}-t${ckpt.tick}.json`;
    a.click();
    URL.revokeObjectURL(url);
    this.showBanner(`Checkpoint saved at tick ${ckpt.tick.toLocaleString()}.`, false);
  }

  private restoreCheckpoint(ckpt: SimCheckpointJson): void {
    this.running = false;
    const requestId = this.exchange.beginLifecycle();
    this.latestSnap = null;
    this.resetFrameMetrics();
    this.updateLatencyHud();
    this.postWorker({ type: "restore_ckpt", ckpt, requestId });
    this.showBanner("Checking checkpoint...", false);
  }

  private tryAutoRestoreFromStorage(): boolean {
    try {
      const raw = localStorage.getItem(STORAGE_CKPT_KEY);
      if (!raw) return false;
      const ckpt = JSON.parse(raw) as SimCheckpointJson;
      if (ckpt.format === "HG_WEB_CKPT_V1") {
        this.restoreCheckpoint(ckpt);
        return true;
      }
    } catch {
      // ignore corrupted storage
    }
    return false;
  }

  private async loadDenseTailFromServer(actionsPrefix: string): Promise<void> {
    try {
      const resp = await fetch("/api/load-dense-tail", { method: "POST" });
      if (!resp.ok) throw new Error("Failed loading dense tail witness");
      const data = (await resp.json()) as { loaded: boolean; tick: number; length: number };
      this.config = {
        ...defaultConfig1000(),
        width: 64,
        height: 64,
        policy: "certified_shortcut",
      };
      this.applyPreset("certified_64x64");
      this.postWorker({ type: "start_action_replay", actions: actionsPrefix });
      this.showBanner(
        `Native dense tail witness loaded (1000x1000 length=${data.length.toLocaleString()}, tick=${data.tick.toLocaleString()}); replaying legal dense tail inputs.`,
        false,
      );
    } catch (err) {
      this.showBanner(err instanceof Error ? err.message : "Replay load failed", true);
    }
  }

  private showBanner(msg: string, isError: boolean): void {
    const el = document.getElementById("status-banner");
    if (!el) return;
    el.textContent = msg;
    el.className = isError ? "banner err" : "banner ok";
  }
}

function setText(id: string, text: string): void {
  const el = document.getElementById(id);
  if (el) el.textContent = text;
}

window.addEventListener("DOMContentLoaded", () => {
  new HamiltonApp();
});
