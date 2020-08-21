// Live telemetry sparklines for FPS, simulation TPS, and occupancy curve.

export class SparklineChart {
  private readonly values: number[] = [];
  private readonly maxPoints: number;

  constructor(maxPoints = 96) {
    this.maxPoints = maxPoints;
  }

  push(v: number): void {
    this.values.push(v);
    if (this.values.length > this.maxPoints) {
      this.values.shift();
    }
  }

  clear(): void {
    this.values.length = 0;
  }

  draw(canvas: HTMLCanvasElement, strokeHex: string, fillHex: string, label: string): void {
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const w = canvas.width;
    const h = canvas.height;
    ctx.clearRect(0, 0, w, h);

    ctx.fillStyle = "rgba(15, 23, 42, 0.55)";
    ctx.fillRect(0, 0, w, h);

    if (this.values.length >= 2) {
      let maxV = 1e-6;
      for (const v of this.values) if (v > maxV) maxV = v;
      ctx.beginPath();
      for (let i = 0; i < this.values.length; i++) {
        const x = (i / (this.maxPoints - 1)) * (w - 4) + 2;
        const y = h - 4 - (this.values[i] / maxV) * (h - 18);
        if (i === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.strokeStyle = strokeHex;
      ctx.lineWidth = 1.6;
      ctx.stroke();

      ctx.lineTo(((this.values.length - 1) / (this.maxPoints - 1)) * (w - 4) + 2, h - 2);
      ctx.lineTo(2, h - 2);
      ctx.closePath();
      ctx.fillStyle = fillHex;
      ctx.fill();
    }

    ctx.fillStyle = "rgba(226, 232, 240, 0.85)";
    ctx.font = "11px ui-monospace, SFMono-Regular, Menlo, monospace";
    const latest = this.values.length > 0 ? this.values[this.values.length - 1] : 0;
    ctx.fillText(`${label}: ${formatCompact(latest)}`, 6, 13);
  }
}

export function formatCompact(n: number): string {
  if (n >= 1e9) return (n / 1e9).toFixed(2) + "B";
  if (n >= 1e6) return (n / 1e6).toFixed(2) + "M";
  if (n >= 1e3) return (n / 1e3).toFixed(1) + "K";
  return n.toFixed(n % 1 === 0 ? 0 : 1);
}
