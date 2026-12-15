import React from 'react';
import {interpolate, useCurrentFrame} from 'remotion';
import {KineticLine, StatBadge} from '../components/KineticType';
import {Stage} from '../components/Stage';
import {Window3D} from '../components/Window3D';
import {SHOW_PALETTES, snap} from '../lib/motion';

const SLICE_LEN = 55;

interface FeatureFlash {
  src: string;
  startFrom: number;
  playbackRate?: number;
  badge: string;
  headline: string;
  x0: number;
  x1: number;
  y0: number;
  y1: number;
  scale0: number;
  scale1: number;
  rotY0: number;
  rotY1: number;
  originX: number;
  originY: number;
  textSide: 'left' | 'right' | 'bottom';
  accent: string;
  glow: string;
}

const FLASHES: FeatureFlash[] = [
  {
    src: 'captures/repair.mp4',
    startFrom: 12,
    badge: 'Auto-Repair',
    headline: 'FIX BROKEN MODS.',
    x0: -60,
    x1: -20,
    y0: 25,
    y1: -10,
    scale0: 1.02,
    scale1: 1.18,
    rotY0: -8,
    rotY1: -3,
    originX: 54,
    originY: 36,
    textSide: 'bottom',
    accent: SHOW_PALETTES.brass.accent,
    glow: SHOW_PALETTES.brass.glow,
  },
  {
    src: 'captures/integrations.mp4',
    startFrom: 108,
    badge: 'Discord RPC',
    headline: 'DISCORD RICH PRESENCE.',
    x0: -50,
    x1: -20,
    y0: -115,
    y1: -138,
    scale0: 1.08,
    scale1: 1.22,
    rotY0: 6,
    rotY1: 2,
    originX: 60,
    originY: 68,
    textSide: 'bottom',
    accent: '#818CF8',
    glow: 'rgba(129, 140, 248, 0.34)',
  },
  {
    src: 'captures/integrations.mp4',
    startFrom: 18,
    badge: 'Profile Links',
    headline: 'PLAYER TRACKERS.',
    x0: -25,
    x1: 10,
    y0: 65,
    y1: 35,
    scale0: 1.0,
    scale1: 1.12,
    rotY0: -7,
    rotY1: -2,
    originX: 48,
    originY: 32,
    textSide: 'bottom',
    accent: SHOW_PALETTES.statlocker.accent,
    glow: SHOW_PALETTES.statlocker.glow,
  },
  {
    src: 'captures/visibility.mp4',
    startFrom: 44,
    playbackRate: 1.35,
    badge: 'Customizable',
    headline: "HIDE WHAT YOU DON'T NEED.",
    x0: 45,
    x1: 10,
    y0: -25,
    y1: -45,
    scale0: 1.0,
    scale1: 1.12,
    rotY0: -6,
    rotY1: 2,
    originX: 46,
    originY: 62,
    textSide: 'bottom',
    accent: SHOW_PALETTES.complock.accent,
    glow: SHOW_PALETTES.complock.glow,
  },
];

export const Beat7FeatureFlashes: React.FC = () => {
  const frame = useCurrentFrame();
  const sliceIdx = Math.min(FLASHES.length - 1, Math.floor(frame / SLICE_LEN));
  const localFrame = frame - sliceIdx * SLICE_LEN;
  const spec = FLASHES[sliceIdx];

  const tSnap = snap(localFrame, 0);
  const progress = interpolate(localFrame, [0, SLICE_LEN], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  const x = interpolate(progress, [0, 1], [spec.x0, spec.x1]);
  const y = interpolate(progress, [0, 1], [spec.y0, spec.y1]);
  const scale = interpolate(tSnap, [0, 1], [0.92, spec.scale0]) + progress * (spec.scale1 - spec.scale0);
  const rotY = interpolate(progress, [0, 1], [spec.rotY0, spec.rotY1]);

  const cutFlash = interpolate(localFrame, [0, 2, 7], [0.32, 0.16, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  const scrimBg =
    spec.textSide === 'left'
      ? 'linear-gradient(90deg, rgba(7,7,7,0.92) 0%, rgba(7,7,7,0.68) 28%, transparent 56%)'
      : spec.textSide === 'right'
        ? 'linear-gradient(270deg, rgba(7,7,7,0.92) 0%, rgba(7,7,7,0.68) 28%, transparent 56%)'
        : 'linear-gradient(0deg, rgba(7,7,7,0.94) 0%, rgba(7,7,7,0.72) 22%, transparent 44%)';

  return (
    <Stage accent={spec.accent} glow={spec.glow} flashOpacity={cutFlash}>
      <Window3D
        key={sliceIdx}
        src={spec.src}
        startFrom={spec.startFrom}
        playbackRate={spec.playbackRate}
        x={x}
        y={y}
        scale={scale}
        rotateX={4}
        rotateY={rotY}
        originX={spec.originX}
        originY={spec.originY}
        accent={spec.accent}
        sheenProgress={progress}
      />

      <div
        style={{
          position: 'absolute',
          inset: 0,
          background: scrimBg,
          pointerEvents: 'none',
        }}
      />

      {spec.textSide === 'bottom' ? (
        <div
          style={{
            position: 'absolute',
            left: 0,
            right: 0,
            bottom: 46,
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            gap: 12,
          }}
        >
          <StatBadge frame={localFrame} delay={2} text={spec.badge} accent={spec.accent} />
          <KineticLine
            frame={localFrame}
            delay={4}
            text={spec.headline}
            size={76}
            color="#F4F1EA"
            align="center"
            fromY={36}
          />
        </div>
      ) : (
        <div
          style={{
            position: 'absolute',
            left: spec.textSide === 'left' ? 74 : undefined,
            right: spec.textSide === 'right' ? 74 : undefined,
            top: 290,
            display: 'flex',
            flexDirection: 'column',
            alignItems: spec.textSide === 'right' ? 'flex-end' : 'flex-start',
            gap: 14,
          }}
        >
          <StatBadge frame={localFrame} delay={2} text={spec.badge} accent={spec.accent} />
          <KineticLine
            frame={localFrame}
            delay={4}
            text={spec.headline}
            size={60}
            color="#F4F1EA"
            align={spec.textSide}
            fromX={spec.textSide === 'left' ? -80 : 80}
            fromY={0}
          />
        </div>
      )}
    </Stage>
  );
};
