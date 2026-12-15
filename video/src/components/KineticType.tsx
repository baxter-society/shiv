import React from 'react';
import {interpolate} from 'remotion';
import {FONT_MONO, FONT_SANS, slam, snap} from '../lib/motion';

interface KineticLineProps {
  frame: number;
  delay?: number;
  text: string;
  size?: number;
  color?: string;
  align?: 'left' | 'center' | 'right';
  fromX?: number;
  fromY?: number;
  fromScale?: number;
  letterSpacing?: string;
  shadow?: boolean;
}

export const KineticLine: React.FC<KineticLineProps> = ({
  frame,
  delay = 0,
  text,
  size = 86,
  color = '#F4F1EA',
  align = 'left',
  fromX = 0,
  fromY = 42,
  fromScale = 1.0,
  letterSpacing = '-0.04em',
  shadow = true,
}) => {
  const p = slam(frame, delay);
  const opacity = interpolate(frame - delay, [0, 7], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  const tx = interpolate(p, [0, 1], [fromX, 0]);
  const ty = interpolate(p, [0, 1], [fromY, 0]);
  const sc = interpolate(p, [0, 1], [fromScale, 1]);

  return (
    <div
      style={{
        fontFamily: FONT_SANS,
        fontWeight: 900,
        fontSize: size,
        lineHeight: 0.96,
        letterSpacing,
        color,
        textAlign: align,
        opacity,
        transform: `translate3d(${tx}px, ${ty}px, 0) scale(${sc})`,
        transformOrigin: align === 'right' ? 'right center' : align === 'center' ? 'center center' : 'left center',
        textShadow: shadow ? '0 14px 40px rgba(0, 0, 0, 0.72)' : undefined,
        whiteSpace: 'nowrap',
      }}
    >
      {text}
    </div>
  );
};

interface StatBadgeProps {
  frame: number;
  delay?: number;
  text: string;
  accent?: string;
  darkText?: boolean;
  scaleFrom?: number;
}

export const StatBadge: React.FC<StatBadgeProps> = ({
  frame,
  delay = 0,
  text,
  accent = '#C9A44C',
  darkText = true,
  scaleFrom = 0.75,
}) => {
  const p = snap(frame, delay);
  const opacity = interpolate(frame - delay, [0, 6], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  const sc = interpolate(p, [0, 1], [scaleFrom, 1]);

  return (
    <div
      style={{
        display: 'inline-flex',
        alignItems: 'center',
        padding: '10px 22px',
        borderRadius: 999,
        background: accent,
        color: darkText ? '#0D0C0B' : '#F4F1EA',
        fontFamily: FONT_MONO,
        fontWeight: 700,
        fontSize: 22,
        letterSpacing: '0.06em',
        textTransform: 'uppercase',
        opacity,
        transform: `scale(${sc})`,
        boxShadow: `0 12px 34px ${accent}55`,
      }}
    >
      {text}
    </div>
  );
};
