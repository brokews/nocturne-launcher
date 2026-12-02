// Interface sounds, synthesised with the Web Audio API so the launcher ships
// without audio assets and stays small. Low, bell-like tones in keeping with
// the gothic atmosphere; the settings switch disables them entirely.

export type SoundName = "click" | "hover" | "success" | "error" | "complete" | "page";

interface Tone {
  frequency: number;
  partial: number;
  duration: number;
  gain: number;
  type: OscillatorType;
}

const TONES: Record<SoundName, Tone> = {
  click: { frequency: 196, partial: 392, duration: 0.16, gain: 0.22, type: "triangle" },
  hover: { frequency: 262, partial: 0, duration: 0.07, gain: 0.07, type: "sine" },
  success: { frequency: 262, partial: 392, duration: 0.42, gain: 0.24, type: "triangle" },
  error: { frequency: 116, partial: 174, duration: 0.46, gain: 0.26, type: "sawtooth" },
  complete: { frequency: 330, partial: 495, duration: 0.55, gain: 0.26, type: "triangle" },
  page: { frequency: 147, partial: 220, duration: 0.2, gain: 0.14, type: "sine" },
};

class SoundEngine {
  private context: AudioContext | null = null;
  private lastPlayed: Record<string, number> = {};
  enabled = true;
  volume = 0.45;

  private ensureContext(): AudioContext | null {
    if (typeof window === "undefined") return null;
    if (!this.context) {
      const Ctor =
        window.AudioContext ??
        (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!Ctor) return null;
      this.context = new Ctor();
    }
    if (this.context.state === "suspended") {
      void this.context.resume();
    }
    return this.context;
  }

  configure(enabled: boolean, volume: number) {
    this.enabled = enabled;
    this.volume = Math.max(0, Math.min(1, volume));
  }

  play(name: SoundName) {
    if (!this.enabled || this.volume <= 0) return;
    const now = typeof performance !== "undefined" ? performance.now() : Date.now();
    // Rate limit so rapid hover movement cannot turn into a drone.
    if (this.lastPlayed[name] && now - this.lastPlayed[name] < 60) return;
    this.lastPlayed[name] = now;

    const context = this.ensureContext();
    if (!context) return;
    const tone = TONES[name];
    const start = context.currentTime;

    const master = context.createGain();
    master.gain.setValueAtTime(0, start);
    master.gain.linearRampToValueAtTime(tone.gain * this.volume, start + 0.012);
    master.gain.exponentialRampToValueAtTime(0.0001, start + tone.duration);
    master.connect(context.destination);

    const layers: Array<[number, number]> = [[tone.frequency, 1]];
    if (tone.partial > 0) layers.push([tone.partial, 0.45]);

    for (const [frequency, level] of layers) {
      const oscillator = context.createOscillator();
      const gain = context.createGain();
      oscillator.type = tone.type;
      oscillator.frequency.setValueAtTime(frequency, start);
      oscillator.frequency.exponentialRampToValueAtTime(frequency * 0.94, start + tone.duration);
      gain.gain.setValueAtTime(level, start);
      oscillator.connect(gain);
      gain.connect(master);
      oscillator.start(start);
      oscillator.stop(start + tone.duration);
    }
  }
}

export const sound = new SoundEngine();
