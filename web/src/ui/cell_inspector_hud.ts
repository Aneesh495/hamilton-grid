// Interactive viewport cursor cell probe inspecting live world coordinates,
// checkerboard parity, CellKind, and Manhattan distances to head & food.

import { CellKind } from "../sim/types.js";
import { WorkerSnapshotPayload } from "../sim/worker.js";

function cellKindLabel(k: CellKind): string {
  switch (k) {
    case CellKind.Empty:
      return "Empty";
    case CellKind.Body:
      return "Body";
    case CellKind.Head:
      return "Head";
    case CellKind.Tail:
      return "Tail";
    case CellKind.Food:
      return "Food";
    case CellKind.Obstacle:
      return "Obstacle";
    case CellKind.Pickup:
      return "Pickup";
    case CellKind.Hazard:
      return "Hazard";
    default:
      return "Unknown";
  }
}

export class CellInspectorHud {
  private readonly host: HTMLElement | null;
  private hoverCellX: number | null = null;
  private hoverCellY: number | null = null;

  constructor(root: HTMLElement) {
    this.host = root.querySelector("#cell-hover-readout");
  }

  public updateHoverFromMouse(
    clientX: number,
    clientY: number,
    canvasRect: DOMRect,
    viewMinX: number,
    viewMinY: number,
    viewMaxX: number,
    viewMaxY: number,
    snap: WorkerSnapshotPayload | null,
  ): void {
    const nx = (clientX - canvasRect.left) / Math.max(1, canvasRect.width);
    const ny = (clientY - canvasRect.top) / Math.max(1, canvasRect.height);
    const wx = Math.floor(viewMinX + nx * (viewMaxX - viewMinX));
    const wy = Math.floor(viewMinY + ny * (viewMaxY - viewMinY));
    this.hoverCellX = wx;
    this.hoverCellY = wy;
    this.render(snap);
  }

  public clearHover(): void {
    this.hoverCellX = null;
    this.hoverCellY = null;
    if (this.host) {
      this.host.textContent = "Hover over grid canvas to inspect cell coordinates, parity, and visit heat.";
    }
  }

  public render(snap: WorkerSnapshotPayload | null): void {
    if (!this.host || this.hoverCellX === null || this.hoverCellY === null || !snap) return;
    const x = this.hoverCellX;
    const y = this.hoverCellY;
    const parity = ((x + y) & 1) === 0 ? "Even" : "Odd";

    let kindStr = "OutOfBounds";
    let heatVal = 0;
    const lx = x - snap.viewX0;
    const ly = y - snap.viewY0;
    if (lx >= 0 && ly >= 0 && lx < snap.gridW && ly < snap.gridH) {
      const idx = ly * snap.gridW + lx;
      kindStr = cellKindLabel(snap.kinds[idx] as CellKind);
      heatVal = snap.heat[idx];
    }
    const dHead = Math.abs(x - snap.telemetry.headX) + Math.abs(y - snap.telemetry.headY);
    const dFood =
      snap.telemetry.foodX !== null && snap.telemetry.foodY !== null
        ? Math.abs(x - snap.telemetry.foodX) + Math.abs(y - snap.telemetry.foodY)
        : null;

    this.host.textContent = `Cell (${x}, ${y}) | Parity=${parity} | Kind=${kindStr} | Heat=${heatVal} | dHead=${dHead}${dFood !== null ? ` | dFood=${dFood}` : ""}`;
  }
}
