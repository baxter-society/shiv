import React from 'react';
import {AbsoluteFill, useCurrentFrame} from 'remotion';

interface StageProps {
  accent?: string;
  glow?: string;
  bgTop?: string;
  bgBottom?: string;
  flashOpacity?: number;
  shakeX?: number;
  shakeY?: number;
  shakeRot?: number;
  gridOpacity?: number;
  children: React.ReactNode;
}

export const Stage: React.FC<StageProps> = ({
  accent = '#C9A44C',
  glow = 'rgba(201, 164, 76, 0.30)',
  bgTop = '#100F0E',
  bgBottom = '#070707',
  flashOpacity = 0,
  shakeX = 0,
  shakeY = 0,
  shakeRot = 0,
  gridOpacity = 0.12,
  children,
}) => {
  const frame = useCurrentFrame();
  const driftX = Math.sin(frame * 0.025) * 40;
  const driftY = Math.cos(frame * 0.02) * 28;
  const gridOffset = (frame * 1.2) % 72;

  return (
    <AbsoluteFill
      style={{
        background: `linear-gradient(175deg, ${bgTop} 0%, ${bgBottom} 100%)`,
        overflow: 'hidden',
      }}
    >
      {/* Subtle drifting architectural grid */}
      <AbsoluteFill
        style={{
          opacity: gridOpacity,
          backgroundImage: `linear-gradient(to right, rgba(255,255,255,0.08) 1px, transparent 1px), linear-gradient(to bottom, rgba(255,255,255,0.08) 1px, transparent 1px)`,
          backgroundSize: '72px 72px',
          backgroundPosition: `${gridOffset}px ${gridOffset * 0.5}px`,
          maskImage:
            'radial-gradient(ellipse 80% 75% at 50% 52%, black 25%, transparent 100%)',
        }}
      />

      {/* Primary ambient spotlight */}
      <div
        style={{
          position: 'absolute',
          left: 960 - 760 + driftX,
          top: 540 - 460 + driftY,
          width: 1520,
          height: 920,
          borderRadius: '50%',
          background: `radial-gradient(ellipse at center, ${glow} 0%, rgba(0,0,0,0) 68%)`,
          filter: 'blur(36px)',
          pointerEvents: 'none',
        }}
      />

      {/* Secondary rim counter-glow */}
      <div
        style={{
          position: 'absolute',
          right: -240 - driftX * 0.6,
          top: -220,
          width: 820,
          height: 620,
          borderRadius: '50%',
          background: `radial-gradient(circle, ${accent}22 0%, transparent 70%)`,
          filter: 'blur(42px)',
          pointerEvents: 'none',
        }}
      />

      {/* Camera shake wrapper */}
      <AbsoluteFill
        style={{
          transform: `translate3d(${shakeX}px, ${shakeY}px, 0) rotate(${shakeRot}deg)`,
        }}
      >
        {children}
      </AbsoluteFill>

      {/* Subtle studio edge vignette */}
      <AbsoluteFill
        style={{
          background:
            'radial-gradient(ellipse 92% 90% at 50% 50%, transparent 62%, rgba(0,0,0,0.62) 100%)',
          pointerEvents: 'none',
        }}
      />

      {/* Impact flash */}
      {flashOpacity > 0.005 ? (
        <AbsoluteFill
          style={{
            backgroundColor: '#FFFFFF',
            opacity: flashOpacity,
            pointerEvents: 'none',
          }}
        />
      ) : null}
    </AbsoluteFill>
  );
};
