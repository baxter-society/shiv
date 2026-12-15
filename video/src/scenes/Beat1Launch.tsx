import React from 'react';
import {AbsoluteFill, interpolate, useCurrentFrame} from 'remotion';
import {KineticLine, StatBadge} from '../components/KineticType';
import {ShivMark} from '../components/ShivBrand';
import {Stage} from '../components/Stage';
import {Window3D} from '../components/Window3D';
import {FONT_MONO, SHOW_PALETTES, shakeOffset, slam, smooth, snap} from '../lib/motion';

export const Beat1Launch: React.FC = () => {
  const frame = useCurrentFrame();
  const palette = SHOW_PALETTES.brass;

  // Quick 00 -> 45 ms stopwatch before window slams open at f=14.
  const msValue = Math.min(45, Math.round(interpolate(frame, [2, 14], [0, 45], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  })));

  const markScale = snap(frame, 0);
  const markExit = interpolate(frame, [13, 21], [1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  const winIn = snap(frame, 14);
  const winOrbit = smooth(frame, 36);
  const shake = shakeOffset(frame, 15, 9, 10);

  const winScale = interpolate(winIn, [0, 1], [0.18, 0.94]) + winOrbit * 0.04;
  const winX = interpolate(winIn, [0, 1], [0, 165]);
  const winY = interpolate(winIn, [0, 1], [28, 10]);
  const winRotX = interpolate(winIn, [0, 1], [20, 5]) - winOrbit * 2;
  const winRotY = interpolate(winIn, [0, 1], [-18, -10]) + winOrbit * 3;
  const sheen = interpolate(frame, [20, 56], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  const counterImpact = slam(frame, 15);

  return (
    <Stage
      accent={palette.accent}
      glow={palette.glow}
      flashOpacity={interpolate(frame, [14, 16, 22], [0, 0.24, 0], {
        extrapolateLeft: 'clamp',
        extrapolateRight: 'clamp',
      })}
      shakeX={shake.x}
      shakeY={shake.y}
      shakeRot={shake.rot}
    >
      {/* Cold-open dagger + stopwatch before window bursts in */}
      {markExit > 0.01 ? (
        <AbsoluteFill
          style={{
            justifyContent: 'center',
            alignItems: 'center',
            opacity: markExit,
            transform: `scale(${interpolate(markScale, [0, 1], [0.65, 1.08])})`,
          }}
        >
          <div style={{display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 18}}>
            <ShivMark size={112} />
            <div
              style={{
                fontFamily: FONT_MONO,
                fontSize: 44,
                fontWeight: 800,
                color: palette.accent,
                letterSpacing: '0.06em',
                fontVariantNumeric: 'tabular-nums',
              }}
            >
              {String(msValue).padStart(2, '0')} MS
            </div>
          </div>
        </AbsoluteFill>
      ) : null}

      {/* Real Shiv Browse window exploding from center into 2.5D right-stage framing */}
      <Window3D
        src="captures/browse.mp4"
        playbackRate={0.08}
        x={winX}
        y={winY}
        scale={winScale}
        rotateX={winRotX}
        rotateY={winRotY}
        opacity={interpolate(frame, [14, 18], [0, 1], {
          extrapolateLeft: 'clamp',
          extrapolateRight: 'clamp',
        })}
        accent={palette.accent}
        sheenProgress={sheen}
      />

      {/* Left-negative-space kinetic callout */}
      <div
        style={{
          position: 'absolute',
          left: 88,
          top: 320,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'flex-start',
          gap: 16,
        }}
      >
        <StatBadge frame={frame} delay={19} text="Instant Launch" accent={palette.accent} />
        <KineticLine
          frame={frame}
          delay={16}
          text="OPENS IN"
          size={82}
          color="#EDE6D6"
          fromX={-80}
          fromY={0}
        />
        <div
          style={{
            fontFamily: FONT_MONO,
            fontSize: 132,
            fontWeight: 900,
            lineHeight: 0.9,
            letterSpacing: '-0.04em',
            color: palette.accent,
            textShadow: `0 18px 50px rgba(0,0,0,0.85), 0 0 40px ${palette.glow}`,
            transform: `scale(${interpolate(counterImpact, [0, 1], [1.65, 1])})`,
            transformOrigin: 'left center',
            opacity: interpolate(frame, [15, 20], [0, 1], {
              extrapolateLeft: 'clamp',
              extrapolateRight: 'clamp',
            }),
          }}
        >
          45 MS
        </div>
      </div>
    </Stage>
  );
};
