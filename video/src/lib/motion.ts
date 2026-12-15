import {interpolate, spring} from 'remotion';

export const FPS = 60;
export const BPM = 120;
export const BEAT = 30;
export const WIDTH = 1920;
export const HEIGHT = 1080;

export const SNAP_SPRING = {damping: 16, stiffness: 260, mass: 0.7};
export const SLAM_SPRING = {damping: 11, stiffness: 320, mass: 0.9};
export const SMOOTH_SPRING = {damping: 24, stiffness: 160, mass: 0.9};

export const FONT_SANS =
  '"Inter Display", "Inter", system-ui, -apple-system, sans-serif';
export const FONT_MONO =
  '"JetBrainsMono NF", "JetBrains Mono", "DejaVu Sans Mono", monospace';

export interface ThemePalette {
  id: string;
  name: string;
  mode: 'DARK' | 'LIGHT';
  accent: string;
  glow: string;
  swatches: [string, string, string, string];
}

export const SHOW_PALETTES = {
  brass: {
    id: 'brass-noir',
    name: 'Brass Noir',
    mode: 'DARK',
    accent: '#C9A44C',
    glow: 'rgba(201, 164, 76, 0.34)',
    swatches: ['#0B0A09', '#1E1B17', '#EDE6D6', '#C9A44C'],
  },
  complock: {
    id: 'complock',
    name: 'CompLock',
    mode: 'DARK',
    accent: '#38BDF8',
    glow: 'rgba(56, 189, 248, 0.34)',
    swatches: ['#0A0C10', '#161A22', '#F2F4F7', '#38BDF8'],
  },
  deadchaps: {
    id: 'deadchaps',
    name: 'Deadchaps',
    mode: 'DARK',
    accent: '#9B72F8',
    glow: 'rgba(155, 114, 248, 0.36)',
    swatches: ['#050506', '#141415', '#FFFFFF', '#9B72F8'],
  },
  statlocker: {
    id: 'statlocker',
    name: 'Statlocker',
    mode: 'DARK',
    accent: '#69E799',
    glow: 'rgba(105, 231, 153, 0.34)',
    swatches: ['#060707', '#121212', '#F7FAFC', '#69E799'],
  },
  cursedJade: {
    id: 'cursed-jade',
    name: 'Cursed Jade',
    mode: 'DARK',
    accent: '#2DD4BF',
    glow: 'rgba(45, 212, 191, 0.34)',
    swatches: ['#080D0E', '#131D20', '#EBF4F3', '#2DD4BF'],
  },
  openCode: {
    id: 'oc-2',
    name: 'OpenCode',
    mode: 'DARK',
    accent: '#3B5CF6',
    glow: 'rgba(59, 92, 246, 0.36)',
    swatches: ['#161616', '#242424', '#E4E5E9', '#3B5CF6'],
  },
  cursedJadeLight: {
    id: 'cursed-jade-light',
    name: 'Cursed Jade',
    mode: 'LIGHT',
    accent: '#2DD4BF',
    glow: 'rgba(45, 212, 191, 0.42)',
    swatches: ['#E2ECE9', '#F9FCFB', '#10201E', '#0F766E'],
  },
} satisfies Record<string, ThemePalette>;

export const snap = (frame: number, delay = 0, config = SNAP_SPRING): number =>
  spring({frame: frame - delay, fps: FPS, config});

export const slam = (frame: number, delay = 0): number =>
  spring({frame: frame - delay, fps: FPS, config: SLAM_SPRING});

export const smooth = (frame: number, delay = 0): number =>
  spring({frame: frame - delay, fps: FPS, config: SMOOTH_SPRING});

export const shakeOffset = (
  frame: number,
  impactFrame: number,
  amplitude = 16,
  decayFrames = 18,
): {x: number; y: number; rot: number} => {
  const dt = frame - impactFrame;
  if (dt < 0 || dt > decayFrames) {
    return {x: 0, y: 0, rot: 0};
  }
  const env = Math.pow(1 - dt / decayFrames, 2.2);
  return {
    x: Math.sin(dt * 2.9) * amplitude * env,
    y: Math.cos(dt * 3.7) * amplitude * 0.85 * env,
    rot: Math.sin(dt * 4.3) * 1.4 * env,
  };
};

export const clamp01 = (v: number): number =>
  interpolate(v, [0, 1], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
