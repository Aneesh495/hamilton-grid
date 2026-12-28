// Serializes each browser frame's step/snapshot transaction. Input timestamps
// live on the main-thread clock and only an acknowledged drawn snapshot can
// complete a latency sample.
import type { Dir } from "../sim/types.js";
import type { InputAck } from "../sim/worker.js";

export interface InputTicket {
  seq: number;
  startedAt: number;
  dir?: Dir | undefined;
}

export class FrameExchange {
  private nextRequestId = 0;
  private nextInputSeq = 0;
  private inFlight: number | null = null;
  private queued: InputTicket | null = null;
  private sent: InputTicket | null = null;
  latencyMs: number | null = null;
  status: "idle" | "pending" | InputAck["status"] = "idle";

  queueInput(startedAt: number, dir?: Dir): void {
    // One unsent direction only. A newer event supersedes an unrendered
    // queued event instead of creating a backlog of obsolete controls.
    this.queued = { seq: ++this.nextInputSeq, startedAt, dir: dir ?? this.queued?.dir };
    this.status = "pending";
    this.latencyMs = null;
  }

  reserve(): number | null {
    if (this.inFlight !== null) return null;
    this.inFlight = ++this.nextRequestId;
    return this.inFlight;
  }

  beginLifecycle(): number {
    this.queued = null;
    this.sent = null;
    this.latencyMs = null;
    this.status = "idle";
    this.inFlight = ++this.nextRequestId;
    return this.inFlight;
  }

  isCurrent(requestId?: number): boolean {
    return requestId !== undefined && requestId === this.inFlight;
  }

  receive(requestId?: number): boolean {
    if (!this.isCurrent(requestId)) return false;
    this.inFlight = null;
    return true;
  }

  takeInput(): InputTicket | null {
    const ticket = this.queued;
    this.queued = null;
    if (ticket) this.sent = ticket;
    return ticket;
  }

  observeDraw(ack: InputAck | null, now: number): boolean {
    if (!this.sent || !ack || ack.seq !== this.sent.seq) return false;
    const sent = this.sent;
    this.sent = null;
    // Don't present an obsolete sample as if it belonged to a newer key.
    if (this.queued) return false;
    this.status = ack.status;
    this.latencyMs = ack.status === "applied" ? Math.max(0, now - sent.startedAt) : null;
    return true;
  }
}
