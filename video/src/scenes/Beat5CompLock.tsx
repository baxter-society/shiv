import React from 'react';
import {interpolate, useCurrentFrame} from 'remotion';
import {KineticLine, StatBadge} from '../components/KineticType';
import {Stage} from '../components/Stage';
import {Window3D} from '../components/Window3D';
import {SHOW_PALETTES, smooth, snap} from '../lib/motion';

export const Beat5CompLock: React.FC = () => {
  const frame = useCurrentFrame();
  const palette = SHOW_PALETTES.complock;

  const entry = snap(frame, 0);
  const push = smooth(frame, 60);

  const winX = interpolate(push, [0, 1], [-80, 110]);
  const winY = interpolate(push, [0, 1], [18, -12]);
  const winScale = interpolate(entry, [0, 1], [0.94, 1.06]) + push * 0.42;
  const winRotY = interpolate(push, [0, 1], [-10, 6]);
  const winRotX = interpolate(push, [0, 1], [8, 3]);

  const title1Out = interpolate(frame, [80, 96], [1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  return (
    <Stage accent={palette.accent} glow={palette.glow}>
      <Window3D
        src="captures/complock.mp4"
        x={winX}
        y={winY}
        scale={winScale}
        rotateX={winRotX}
        rotateY={winRotY}
        originX={42}
        originY={52}
        accent={palette.accent}
        sheenProgress={interpolate(frame, [10, 56], [0, 1], {
          extrapolateLeft: 'clamp',
          extrapolateRight: 'clamp',
        })}
      />

      {/* Directional bottom-right contrast scrim for second callout */}
      <div
        style={{
          position: 'absolute',
          inset: 0,
          background:
            'linear-gradient(0deg, rgba(7,7,7,0.92) 0%, rgba(7,7,7,0.68) 22%, transparent 45%)',
          opacity: interpolate(frame, [86, 102], [0, 1], {
            extrapolateLeft: 'clamp',
            extrapolateRight: 'clamp',
          }),
          pointerEvents: 'none',
        }}
      />

      {/* Top-left callout during "+50.2% avg" right-panel reveal */}
      <div
        style={{
          position: 'absolute',
          left: 80,
          top: 76,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'flex-start',
          gap: 12,
          opacity: title1Out,
        }}
      >
        <StatBadge frame={frame} delay={4} text="CompLock Built In" accent={palette.accent} />
        <KineticLine frame={frame} delay={8} text="UP TO +50% FPS" size={94} color="#F4F1EA" fromX={-80} fromY={0} />
      </div>

      {/* Moves to bottom-right as camera pushes into live Particle Pruning wipe */}
      <div
        style={{
          position: 'absolute',
          right: 78,
          bottom: 78,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'flex-end',
          gap: 12,
        }}
      >
        <KineticLine
          frame={frame}
          delay={90}
          text="ZERO BLIND TWEAKS."
          size={76}
          color="#F4F1EA"
          align="right"
          fromX={100}
          fromY={0}
        />
        <KineticLine
          frame={frame}
          delay={98}
          text="PREVIEW EVERY FPS GAIN."
          size={48}
          color={palette.accent}
          align="right"
          fromX={100}
          fromY={0}
        />
      </div>
    </Stage>
  );
};
