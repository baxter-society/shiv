import React from 'react';
import {OffthreadVideo, staticFile} from 'remotion';

interface Window3DProps {
  src: string;
  startFrom?: number;
  playbackRate?: number;
  x?: number;
  y?: number;
  scale?: number;
  rotateX?: number;
  rotateY?: number;
  rotateZ?: number;
  originX?: number;
  originY?: number;
  opacity?: number;
  accent?: string;
  sheenProgress?: number;
  width?: number;
  height?: number;
}

export const Window3D: React.FC<Window3DProps> = ({
  src,
  startFrom = 0,
  playbackRate = 1,
  x = 0,
  y = 0,
  scale = 1,
  rotateX = 0,
  rotateY = 0,
  rotateZ = 0,
  originX = 50,
  originY = 50,
  opacity = 1,
  accent = '#C9A44C',
  sheenProgress = -1,
  width = 1280,
  height = 720,
}) => {
  const left = (1920 - width) / 2 + x;
  const top = (1080 - height) / 2 + y;

  return (
    <div
      style={{
        position: 'absolute',
        left,
        top,
        width,
        height,
        opacity,
        perspective: 1650,
        transformStyle: 'preserve-3d',
        pointerEvents: 'none',
      }}
    >
      <div
        style={{
          width: '100%',
          height: '100%',
          transformOrigin: `${originX}% ${originY}%`,
          transform: `scale(${scale}) rotateX(${rotateX}deg) rotateY(${rotateY}deg) rotateZ(${rotateZ}deg)`,
          borderRadius: 18,
          overflow: 'hidden',
          position: 'relative',
          boxShadow: `0 46px 120px rgba(0, 0, 0, 0.78), 0 0 60px ${accent}22, 0 0 0 1px rgba(255, 255, 255, 0.14)`,
          backgroundColor: '#121110',
        }}
      >
        <OffthreadVideo
          src={staticFile(src)}
          startFrom={startFrom}
          playbackRate={playbackRate}
          muted
          style={{
            width: '100%',
            height: '100%',
            objectFit: 'cover',
            display: 'block',
          }}
        />

        {/* Animated specular glass sheen */}
        {sheenProgress >= 0 && sheenProgress <= 1 ? (
          <div
            style={{
              position: 'absolute',
              inset: -200,
              background:
                'linear-gradient(108deg, transparent 36%, rgba(255,255,255,0.12) 49%, rgba(255,255,255,0.03) 56%, transparent 65%)',
              transform: `translateX(${(sheenProgress - 0.5) * 2200}px)`,
              pointerEvents: 'none',
            }}
          />
        ) : null}

        {/* Top-lit crisp bezel highlight */}
        <div
          style={{
            position: 'absolute',
            inset: 0,
            borderRadius: 18,
            boxShadow: 'inset 0 1px 0 rgba(255, 255, 255, 0.24)',
            pointerEvents: 'none',
          }}
        />
      </div>
    </div>
  );
};
