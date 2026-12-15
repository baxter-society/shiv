import React from 'react';
import {AbsoluteFill, interpolate, useCurrentFrame} from 'remotion';
import {KineticLine, StatBadge} from '../components/KineticType';
import {ShivWordmark} from '../components/ShivBrand';
import {Stage} from '../components/Stage';
import {FONT_MONO, FONT_SANS, SHOW_PALETTES, slam, snap} from '../lib/motion';

const OUTRO_FRAME = 122;

const LinuxIcon: React.FC<{size?: number; color?: string}> = ({size = 38, color = '#C9A44C'}) => (
  <svg viewBox="0 0 24 24" width={size} height={size} fill="none" stroke={color} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
    <path d="M4 17l6-6-6-6" />
    <path d="M12 19h8" />
  </svg>
);

const MacIcon: React.FC<{size?: number; color?: string}> = ({size = 36, color = '#EDE6D6'}) => (
  <svg viewBox="0 0 24 24" width={size} height={size} fill="none" stroke={color} strokeWidth="1.9" strokeLinecap="round" strokeLinejoin="round">
    <rect x="3" y="4" width="18" height="16" rx="4" />
    <path d="M12 4c-1.5 5-1.5 11 0 16" />
    <path d="M7.5 9.5v.5M16.5 9.5v.5" strokeWidth="2.4" />
    <path d="M8.5 14.5c1.8 1.5 5.2 1.5 7 0" />
  </svg>
);

const WindowsIcon: React.FC<{size?: number; color?: string}> = ({size = 34, color = '#60A5FA'}) => (
  <svg viewBox="0 0 24 24" width={size} height={size} fill={color}>
    <path d="M3 4.8L11.2 3.5V11.3H3V4.8ZM12.6 3.3L21 2V11.3H12.6V3.3ZM3 12.7H11.2V20.5L3 19.2V12.7ZM12.6 12.7H21V22L12.6 20.7V12.7Z" />
  </svg>
);

interface PlatformBeat {
  start: number;
  label: string;
  sub: string;
  tag: string;
  accent: string;
  icon: React.ReactNode;
}

const PLATFORMS: PlatformBeat[] = [
  {
    start: 0,
    label: 'FIRST-CLASS',
    sub: 'LINUX.',
    tag: 'WAYLAND · X11 · STEAM DECK',
    accent: '#C9A44C',
    icon: <LinuxIcon />,
  },
  {
    start: 38,
    label: 'EVEN macOS',
    sub: 'WORKS.',
    tag: 'APPLE SILICON · METAL',
    accent: '#EDE6D6',
    icon: <MacIcon />,
  },
  {
    start: 76,
    label: 'AND YES,',
    sub: 'WINDOWS TOO.',
    tag: 'WINDOWS 10 & 11',
    accent: '#7DD3FC',
    icon: <WindowsIcon color="#7DD3FC" />,
  },
];

export const Beat8PlatformsDownload: React.FC = () => {
  const frame = useCurrentFrame();
  const palette = SHOW_PALETTES.brass;
  const isOutro = frame >= OUTRO_FRAME;

  const outroLogo = slam(frame, OUTRO_FRAME + 4);
  const outroOpacity = interpolate(frame, [OUTRO_FRAME + 2, OUTRO_FRAME + 10], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  const pulseGlow = isOutro ? 0.85 + Math.sin((frame - OUTRO_FRAME) * 0.12) * 0.15 : 1;

  // Determine active spotlight platform index
  let activeIdx = 0;
  for (let i = 0; i < PLATFORMS.length; i++) {
    if (frame >= PLATFORMS[i].start) {
      activeIdx = i;
    }
  }
  const current = PLATFORMS[activeIdx];

  return (
    <Stage
      accent={isOutro ? palette.accent : current.accent}
      glow={isOutro ? `rgba(201, 164, 76, ${(0.34 * pulseGlow).toFixed(2)})` : palette.glow}
      flashOpacity={
        frame >= OUTRO_FRAME && frame < OUTRO_FRAME + 8
          ? interpolate(frame, [OUTRO_FRAME, OUTRO_FRAME + 2, OUTRO_FRAME + 8], [0, 0.34, 0])
          : frame === 38 || frame === 76
            ? 0.14
            : 0
      }
    >
      {/* Part A: Kinetic 3-platform rollout */}
      {!isOutro ? (
        <AbsoluteFill
          style={{
            justifyContent: 'center',
            alignItems: 'center',
            padding: '0 96px',
          }}
        >
          <div
            style={{
              width: '100%',
              maxWidth: 1600,
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              gap: 36,
            }}
          >
            <StatBadge frame={frame} delay={2} text="Built Cross-Platform" accent={palette.accent} />

            {/* 3 crisp OS cards popping in sequentially */}
            <div
              style={{
                width: '100%',
                display: 'flex',
                justifyContent: 'center',
                alignItems: 'stretch',
                gap: 28,
              }}
            >
              {PLATFORMS.map((item, idx) => {
                const visible = frame >= item.start;
                const enter = snap(frame, item.start);
                const isActive = idx === activeIdx;
                const sc = visible
                  ? interpolate(enter, [0, 1], [0.78, isActive ? 1.04 : 0.96])
                  : 0.78;
                const y = visible ? interpolate(enter, [0, 1], [44, 0]) : 44;
                const op = visible
                  ? interpolate(frame - item.start, [0, 5], [0, isActive ? 1 : 0.68], {
                      extrapolateLeft: 'clamp',
                      extrapolateRight: 'clamp',
                    })
                  : 0;

                return (
                  <div
                    key={item.sub}
                    style={{
                      flex: 1,
                      minWidth: 0,
                      padding: '34px 34px 38px',
                      borderRadius: 22,
                      backgroundColor: isActive ? 'rgba(24, 22, 19, 0.94)' : 'rgba(14, 14, 15, 0.72)',
                      border: `2px solid ${isActive ? item.accent : 'rgba(255,255,255,0.14)'}`,
                      boxShadow: isActive
                        ? `0 28px 70px rgba(0,0,0,0.75), 0 0 36px ${item.accent}33`
                        : '0 18px 40px rgba(0,0,0,0.55)',
                      opacity: op,
                      transform: `translate3d(0, ${y}px, 0) scale(${sc})`,
                      display: 'flex',
                      flexDirection: 'column',
                      gap: 18,
                    }}
                  >
                    <div style={{display: 'flex', alignItems: 'center', justifyContent: 'space-between'}}>
                      <div
                        style={{
                          width: 64,
                          height: 64,
                          borderRadius: 16,
                          backgroundColor: 'rgba(255,255,255,0.06)',
                          border: `1px solid ${item.accent}44`,
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                        }}
                      >
                        {item.icon}
                      </div>
                      <div
                        style={{
                          fontFamily: FONT_MONO,
                          fontSize: 13,
                          fontWeight: 700,
                          letterSpacing: '0.1em',
                          color: item.accent,
                        }}
                      >
                        {item.tag}
                      </div>
                    </div>

                    <div style={{display: 'flex', flexDirection: 'column', gap: 4}}>
                      <div
                        style={{
                          fontFamily: FONT_SANS,
                          fontSize: 34,
                          fontWeight: 800,
                          letterSpacing: '-0.02em',
                          color: '#A69F90',
                          lineHeight: 1.0,
                        }}
                      >
                        {item.label}
                      </div>
                      <div
                        style={{
                          fontFamily: FONT_SANS,
                          fontSize: 50,
                          fontWeight: 900,
                          letterSpacing: '-0.04em',
                          color: isActive ? item.accent : '#EDE6D6',
                          lineHeight: 0.96,
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {item.sub}
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
        </AbsoluteFill>
      ) : null}

      {/* Part B: Closing CTA ("Download now — it's tiny") */}
      {isOutro ? (
        <AbsoluteFill
          style={{
            justifyContent: 'center',
            alignItems: 'center',
            opacity: outroOpacity,
          }}
        >
          <div
            style={{
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              gap: 28,
              transform: `scale(${interpolate(outroLogo, [0, 1], [1.4, 1])})`,
            }}
          >
            <ShivWordmark width={430} />
            <KineticLine
              frame={frame}
              delay={OUTRO_FRAME + 10}
              text="DOWNLOAD NOW."
              size={84}
              color="#F4F1EA"
              align="center"
              fromY={28}
              letterSpacing="-0.03em"
            />
            <div
              style={{
                display: 'inline-flex',
                alignItems: 'center',
                gap: 16,
                padding: '16px 34px',
                borderRadius: 999,
                backgroundColor: palette.accent,
                color: '#0D0C0B',
                fontFamily: FONT_MONO,
                fontSize: 28,
                fontWeight: 900,
                letterSpacing: '0.08em',
                textTransform: 'uppercase',
                boxShadow: `0 18px 52px ${palette.glow}`,
                opacity: interpolate(frame, [OUTRO_FRAME + 18, OUTRO_FRAME + 26], [0, 1], {
                  extrapolateLeft: 'clamp',
                  extrapolateRight: 'clamp',
                }),
                transform: `scale(${interpolate(snap(frame, OUTRO_FRAME + 18), [0, 1], [0.8, 1])})`,
              }}
            >
              IT'S TINY · ~22 MB
            </div>
            <div
              style={{
                marginTop: 8,
                fontFamily: FONT_MONO,
                fontSize: 18,
                fontWeight: 700,
                letterSpacing: '0.14em',
                color: '#A69F90',
                opacity: interpolate(frame, [OUTRO_FRAME + 28, OUTRO_FRAME + 38], [0, 1], {
                  extrapolateLeft: 'clamp',
                  extrapolateRight: 'clamp',
                }),
              }}
            >
              LINUX · macOS · WINDOWS
            </div>
          </div>
        </AbsoluteFill>
      ) : null}
    </Stage>
  );
};
