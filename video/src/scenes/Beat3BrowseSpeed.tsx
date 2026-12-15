import React from 'react';
import {CameraMotionBlur} from '@remotion/motion-blur';
import {interpolate, useCurrentFrame} from 'remotion';
import {KineticLine, StatBadge} from '../components/KineticType';
import {Stage} from '../components/Stage';
import {Window3D} from '../components/Window3D';
import {SHOW_PALETTES, smooth, snap} from '../lib/motion';

export const Beat3BrowseSpeed: React.FC = () => {
  const frame = useCurrentFrame();
  const palette = SHOW_PALETTES.brass;

  const entry = snap(frame, 0);
  const orbit = smooth(frame, 58);
  const push = smooth(frame, 102);

  const winX = interpolate(orbit, [0, 1], [-150, 150]);
  const winY = interpolate(push, [0, 1], [15, -35]);
  const winScale = interpolate(entry, [0, 1], [0.92, 1.14]) + push * 0.24;
  const winRotY = interpolate(orbit, [0, 1], [14, -12]);
  const winRotX = interpolate(orbit, [0, 1], [6, 3]);
  const sheen = interpolate(frame, [12, 58], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  const phase1Out = interpolate(frame, [74, 90], [1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  return (
    <Stage accent={palette.accent} glow={palette.glow}>
      <CameraMotionBlur shutterAngle={180} samples={5}>
        <Window3D
          src="captures/browse.mp4"
          playbackRate={1.02}
          x={winX}
          y={winY}
          scale={winScale}
          rotateX={winRotX}
          rotateY={winRotY}
          originX={58}
          originY={54}
          accent={palette.accent}
          sheenProgress={sheen}
        />
      </CameraMotionBlur>

      {/* Directional contrast scrims so moving kinetic type always pops cleanly */}
      <div
        style={{
          position: 'absolute',
          inset: 0,
          background:
            'radial-gradient(ellipse 46% 52% at 88% 42%, rgba(7,7,7,0.88) 0%, rgba(7,7,7,0.52) 55%, transparent 100%)',
          opacity: phase1Out,
          pointerEvents: 'none',
        }}
      />
      <div
        style={{
          position: 'absolute',
          inset: 0,
          background:
            'radial-gradient(ellipse 52% 48% at 14% 88%, rgba(7,7,7,0.92) 0%, rgba(7,7,7,0.62) 55%, transparent 100%)',
          opacity: interpolate(frame, [84, 98], [0, 1], {
            extrapolateLeft: 'clamp',
            extrapolateRight: 'clamp',
          }),
          pointerEvents: 'none',
        }}
      />

      {/* Moving Beat A: Right side while window tilts left */}
      <div
        style={{
          position: 'absolute',
          right: 84,
          top: 290,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'flex-end',
          gap: 14,
          opacity: phase1Out,
        }}
      >
        <StatBadge frame={frame} delay={4} text="14,169 Mods" accent={palette.accent} />
        <KineticLine
          frame={frame}
          delay={6}
          text="INSTANT UI."
          size={92}
          color="#F4F1EA"
          align="right"
          fromX={110}
          fromY={0}
        />
        <KineticLine
          frame={frame}
          delay={12}
          text="ZERO STUTTER."
          size={64}
          color={palette.accent}
          align="right"
          fromX={110}
          fromY={0}
        />
      </div>

      {/* Moving Beat B: Sweeps into bottom-left as camera counter-orbits */}
      <div
        style={{
          position: 'absolute',
          left: 84,
          bottom: 92,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'flex-start',
          gap: 10,
        }}
      >
        <KineticLine
          frame={frame}
          delay={88}
          text="NO LAG."
          size={110}
          color="#F4F1EA"
          fromX={-120}
          fromY={0}
        />
        <KineticLine
          frame={frame}
          delay={95}
          text="EVER."
          size={110}
          color={palette.accent}
          fromX={-120}
          fromY={0}
        />
      </div>
    </Stage>
  );
};
