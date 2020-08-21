// Subtle optional WebAudio procedural synth feedback (muted by default).

export class SynthAudio {
  private ctx: AudioContext | null = null;
  enabled = false;

  toggle(): boolean {
    this.enabled = !this.enabled;
    if (this.enabled && !this.ctx && typeof AudioContext !== "undefined") {
      this.ctx = new AudioContext();
    }
    return this.enabled;
  }

  playFood(): void {
    if (!this.enabled || !this.ctx) return;
    this.tone(587.33, 0.055, "triangle", 0.05);
  }

  playVictory(): void {
    if (!this.enabled || !this.ctx) return;
    this.tone(523.25, 0.12, "sine", 0.07);
    setTimeout(() => this.tone(659.25, 0.12, "sine", 0.07), 90);
    setTimeout(() => this.tone(783.99, 0.22, "sine", 0.08), 180);
  }

  playCollision(): void {
    if (!this.enabled || !this.ctx) return;
    this.tone(130.81, 0.18, "sawtooth", 0.06);
  }

  private tone(freq: number, dur: number, type: OscillatorType, gainVal: number): void {
    if (!this.ctx) return;
    if (this.ctx.state === "suspended") void this.ctx.resume();
    const osc = this.ctx.createOscillator();
    const gain = this.ctx.createGain();
    osc.type = type;
    osc.frequency.value = freq;
    gain.gain.setValueAtTime(gainVal, this.ctx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.0001, this.ctx.currentTime + dur);
    osc.connect(gain);
    gain.connect(this.ctx.destination);
    osc.start();
    osc.stop(this.ctx.currentTime + dur);
  }
}
