// Native Rust server WebSocket bridge client for streaming 1000x1000 native runs
// and inspecting binary viewport slices in real time.

export interface NativeStateSlice {
  tick: number;
  length: number;
  foods_eaten: number;
  width: number;
  height: number;
  head: [number, number];
  food: [number, number] | null;
  terminal: string | null;
  cells: Array<[number, number, number, number]>;
}

export class NativeBridgeClient {
  private ws: WebSocket | null = null;
  private onSlice: (slice: NativeStateSlice) => void;
  private onStatus: (msg: string, isErr: boolean) => void;
  connected = false;

  constructor(
    onSlice: (slice: NativeStateSlice) => void,
    onStatus: (msg: string, isErr: boolean) => void,
  ) {
    this.onSlice = onSlice;
    this.onStatus = onStatus;
  }

  connect(): void {
    if (this.ws && this.connected) return;
    const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
    const url = `${proto}//${window.location.host}/ws`;
    try {
      const ws = new WebSocket(url);
      ws.onopen = () => {
        this.connected = true;
        this.onStatus("Connected to native Rust simulation WebSocket.", false);
      };
      ws.onmessage = (ev) => {
        try {
          const parsed = JSON.parse(String(ev.data)) as NativeStateSlice;
          this.onSlice(parsed);
        } catch {
          // ignore malformed frames
        }
      };
      ws.onerror = () => {
        this.connected = false;
        this.onStatus("Native WebSocket unavailable (run via make demo).", true);
      };
      ws.onclose = () => {
        this.connected = false;
      };
      this.ws = ws;
    } catch {
      this.onStatus("WebSocket connection failed.", true);
    }
  }

  requestStep(steps: number, x: number, y: number, w: number, h: number): void {
    if (!this.ws || !this.connected) return;
    this.ws.send(JSON.stringify({ steps, x, y, w, h }));
  }

  disconnect(): void {
    if (this.ws) {
      this.ws.close();
      this.ws = null;
    }
    this.connected = false;
  }
}
