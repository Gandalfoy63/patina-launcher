import type { Platform } from "@patina/bindings/Platform";

/**
 * Menu sounds and rumble for Big Picture. Sounds are short tones made with
 * Web Audio, so no sound files ship; their pitch follows the platform theme.
 */
export type Cue = "move" | "select" | "back";
export type PlatformFamily = "nintendo" | "playstation" | "xbox" | "sega";

const FAMILIES: Partial<Record<Platform, PlatformFamily>> = {
  switch: "nintendo",
  n3ds: "nintendo",
  wii_u: "nintendo",
  game_cube: "nintendo",
  wii: "nintendo",
  nds: "nintendo",
  n64: "nintendo",
  nes: "nintendo",
  snes: "nintendo",
  gb: "nintendo",
  gbc: "nintendo",
  gba: "nintendo",
  ps1: "playstation",
  ps2: "playstation",
  ps3: "playstation",
  ps4: "playstation",
  ps5: "playstation",
  psp: "playstation",
  xbox360: "xbox",
  xbox_series: "xbox",
  genesis: "sega",
  saturn: "sega",
  dreamcast: "sega",
};

export function platformFamily(platform: Platform | null | undefined): PlatformFamily | undefined {
  return platform ? FAMILIES[platform] : undefined;
}

/** Each cue's notes in hertz, played one after the other. */
const CUE_NOTES: Record<Cue, number[]> = {
  move: [660],
  select: [660, 990],
  back: [660, 440],
};
const PITCH: Record<PlatformFamily, number> = {
  nintendo: 1.12,
  playstation: 0.94,
  xbox: 1,
  sega: 1.06,
};
const NOTE_SECONDS = 0.045;
/** Full volume stays quiet: these are menu ticks, not alerts. */
const MAX_GAIN = 0.12;
const RUMBLE_MS: Record<Cue, number> = { move: 16, select: 32, back: 32 };
const RUMBLE_SCALE: Record<Cue, number> = { move: 0.35, select: 0.7, back: 0.5 };
const PERCENT = 100;

let volume = 0;
let rumble = 0;
let family: PlatformFamily | undefined;
let audio: AudioContext | undefined;

export function configureFeedback(options: { volume: number; rumble: number }) {
  volume = options.volume;
  rumble = options.rumble;
}

export function setFeedbackFamily(next: PlatformFamily | undefined) {
  family = next;
}

function playTone(cue: Cue) {
  if (volume <= 0) return;
  audio ??= new AudioContext();
  const context = audio;
  const pitch = family ? PITCH[family] : 1;
  const gainValue = (volume / PERCENT) * MAX_GAIN;
  CUE_NOTES[cue].forEach((frequency, index) => {
    const start = context.currentTime + index * NOTE_SECONDS;
    const oscillator = context.createOscillator();
    const gain = context.createGain();
    oscillator.type = "triangle";
    oscillator.frequency.value = frequency * pitch;
    gain.gain.setValueAtTime(gainValue, start);
    gain.gain.exponentialRampToValueAtTime(0.0001, start + NOTE_SECONDS);
    oscillator.connect(gain).connect(context.destination);
    oscillator.start(start);
    oscillator.stop(start + NOTE_SECONDS);
  });
}

function playRumble(
  cue: Cue,
  pad: { vibrationActuator?: GamepadHapticActuator | null } | undefined,
) {
  const actuator = pad?.vibrationActuator;
  if (rumble <= 0 || !actuator || typeof actuator.playEffect !== "function") return;
  // Not every WebView supports rumble; it is a nicety, so a refusal is fine.
  actuator
    .playEffect("dual-rumble", {
      duration: RUMBLE_MS[cue],
      strongMagnitude: 0,
      weakMagnitude: (rumble / PERCENT) * RUMBLE_SCALE[cue],
    })
    .catch((error: unknown) => console.debug("rumble refused", error));
}

export function playCue(cue: Cue, pad?: { vibrationActuator?: GamepadHapticActuator | null }) {
  playTone(cue);
  playRumble(cue, pad);
}
