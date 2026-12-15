import React from 'react';
import {AbsoluteFill, interpolate, useCurrentFrame} from 'remotion';
import {KineticLine, StatBadge} from '../components/KineticType';
import {Stage} from '../components/Stage';
import {FONT_MONO, FONT_SANS, shakeOffset, slam, snap} from '../lib/motion';

const IMPACT_FRAME = 46;

const SHARDS = Array.from({length: 16}, (_, idx) => {
  const angle = (idx / 16) * Math.PI * 2 + (idx % 2 === 0 ? 0.14 : -0.11);
  const speed = 18 + (idx % 5) * 9;
  const size = 24 + (idx % 4) * 14;
  return {
    vx: Math.cos(angle) * speed,
    vy: Math.sin(angle) * speed - 6,
    rotSpeed: (idx % 2 === 0 ? 1 : -1) * (10 + (idx % 4) * 5),
    size,
    isRed: idx % 3 !== 0,
  };
});

export const Beat2MemorySmash: React.FC = () => {
  const frame = useCurrentFrame();
  const isPostSmash = frame >= IMPACT_FRAME;

  // Ramp counter aggressively past 1000 MB before getting crushed at IMPACT_FRAME.
  const countProgress = interpolate(frame, [2, 43], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  const curved = Math.pow(countProgress, 1.3);
  const mbCount = Math.round(140 + curved * 1078);
  const isDanger = mbCount >= 1000;

  // Anticipation tremor builds as counter clears 1000 MB.
  const tremorAmt = isDanger && !isPostSmash ? interpolate(frame, [32, 45], [3, 12], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  }) : 0;
  const tremorX = Math.sin(frame * 2.7) * tremorAmt;
  const tremorY = Math.cos(frame * 3.4) * tremorAmt * 0.7;

  const impactShake = shakeOffset(frame, IMPACT_FRAME, 22, 18);
  const smashSpring = slam(frame, IMPACT_FRAME);
  const smashOpacity = interpolate(frame, [IMPACT_FRAME, IMPACT_FRAME + 3], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  // Bars emerge quickly after impact recoil settles.
  const barsIn = snap(frame, IMPACT_FRAME + 12);
  const otherBarW = interpolate(barsIn, [0, 1], [0, 740]);
  const shivBarW = interpolate(snap(frame, IMPACT_FRAME + 18), [0, 1], [0, 120]);

  const dtSmash = frame - IMPACT_FRAME;

  return (
    <Stage
      accent={isPostSmash ? '#C9A44C' : isDanger ? '#F25252' : '#E5B969'}
      glow={
        isPostSmash
          ? 'rgba(201, 164, 76, 0.34)'
          : isDanger
            ? 'rgba(242, 82, 82, 0.38)'
            : 'rgba(229, 185, 105, 0.22)'
      }
      flashOpacity={interpolate(frame, [IMPACT_FRAME, IMPACT_FRAME + 2, IMPACT_FRAME + 9], [0, 0.55, 0], {
        extrapolateLeft: 'clamp',
        extrapolateRight: 'clamp',
      })}
      shakeX={impactShake.x}
      shakeY={impactShake.y}
      shakeRot={impactShake.rot}
    >
      {/* Phase 1: Bloated counter climbing over 1000 MB */}
      {!isPostSmash ? (
        <AbsoluteFill
          style={{
            justifyContent: 'center',
            alignItems: 'center',
            transform: `translate3d(${tremorX}px, ${tremorY}px, 0)`,
          }}
        >
          <div style={{display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 22}}>
            <div
              style={{
                fontFamily: FONT_MONO,
                fontSize: 26,
                fontWeight: 700,
                letterSpacing: '0.18em',
                color: isDanger ? '#FCA5A5' : '#A69F90',
                textTransform: 'uppercase',
              }}
            >
              OTHER MOD MANAGERS
            </div>
            <div
              style={{
                fontFamily: FONT_MONO,
                fontSize: 196,
                fontWeight: 900,
                lineHeight: 0.9,
                letterSpacing: '-0.05em',
                fontVariantNumeric: 'tabular-nums',
                color: isDanger ? '#FF4D4F' : '#EDE6D6',
                textShadow: isDanger
                  ? '0 0 70px rgba(255, 77, 79, 0.65), 0 20px 50px rgba(0,0,0,0.9)'
                  : '0 20px 50px rgba(0,0,0,0.85)',
                transform: `scale(${1 + (isDanger ? 0.06 : 0)})`,
              }}
            >
              {mbCount.toLocaleString('en-US')} MB
            </div>
          </div>
        </AbsoluteFill>
      ) : null}

      {/* Crushed counter halves + flying shards at impact */}
      {isPostSmash && dtSmash < 45 ? (
        <AbsoluteFill style={{justifyContent: 'center', alignItems: 'center', pointerEvents: 'none'}}>
          {[-1, 1].map((dir) => {
            const p = dtSmash / 45;
            const x = dir * (60 + dtSmash * 28);
            const y = dtSmash * dtSmash * 0.7 - dtSmash * 6;
            const rot = dir * dtSmash * 3.8;
            const op = interpolate(p, [0, 0.75], [0.95, 0], {
              extrapolateLeft: 'clamp',
              extrapolateRight: 'clamp',
            });
            return (
              <div
                key={dir}
                style={{
                  position: 'absolute',
                  fontFamily: FONT_MONO,
                  fontSize: 170,
                  fontWeight: 900,
                  color: '#FF4D4F',
                  opacity: op,
                  transform: `translate3d(${x}px, ${y}px, 0) rotate(${rot}deg)`,
                  clipPath:
                    dir < 0
                      ? 'polygon(0 0, 52% 0, 44% 100%, 0 100%)'
                      : 'polygon(52% 0, 100% 0, 100% 100%, 44% 100%)',
                }}
              >
                1,218 MB
              </div>
            );
          })}

          {SHARDS.map((s, idx) => {
            const x = s.vx * dtSmash;
            const y = s.vy * dtSmash + 0.55 * dtSmash * dtSmash;
            const rot = s.rotSpeed * dtSmash;
            const op = interpolate(dtSmash, [0, 32], [1, 0], {
              extrapolateLeft: 'clamp',
              extrapolateRight: 'clamp',
            });
            return (
              <div
                key={idx}
                style={{
                  position: 'absolute',
                  width: s.size,
                  height: s.size * 0.72,
                  backgroundColor: s.isRed ? '#FF4D4F' : '#EDE6D6',
                  opacity: op,
                  clipPath: 'polygon(0 15%, 100% 0, 68% 100%)',
                  transform: `translate3d(${x}px, ${y}px, 0) rotate(${rot}deg)`,
                }}
              />
            );
          })}
        </AbsoluteFill>
      ) : null}

      {/* Phase 2: "4× LESS MEMORY" slam + clean visual comparison bars */}
      {isPostSmash ? (
        <AbsoluteFill
          style={{
            justifyContent: 'center',
            alignItems: 'center',
            paddingTop: 20,
          }}
        >
          <div style={{display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 26}}>
            <StatBadge frame={frame} delay={IMPACT_FRAME + 4} text="~175 MB vs 1,100+ MB" accent="#C9A44C" />
            <div
              style={{
                fontFamily: FONT_SANS,
                fontSize: 146,
                fontWeight: 900,
                lineHeight: 0.92,
                letterSpacing: '-0.05em',
                color: '#F4F1EA',
                opacity: smashOpacity,
                transform: `scale(${interpolate(smashSpring, [0, 1], [3.0, 1])})`,
                textShadow: '0 24px 60px rgba(0,0,0,0.9)',
              }}
            >
              4× LESS MEMORY
            </div>
            <KineticLine
              frame={frame}
              delay={IMPACT_FRAME + 8}
              text="THAN OTHER MOD MANAGERS"
              size={44}
              color="#C9A44C"
              align="center"
              fromY={24}
            />

            {/* Visual comparison bars */}
            <div
              style={{
                marginTop: 24,
                width: 1080,
                display: 'flex',
                flexDirection: 'column',
                gap: 18,
                opacity: interpolate(frame, [IMPACT_FRAME + 10, IMPACT_FRAME + 18], [0, 1], {
                  extrapolateLeft: 'clamp',
                  extrapolateRight: 'clamp',
                }),
              }}
            >
              <div style={{display: 'flex', alignItems: 'center', gap: 20}}>
                <div
                  style={{
                    width: 170,
                    fontFamily: FONT_MONO,
                    fontSize: 18,
                    color: '#A69F90',
                    textAlign: 'right',
                  }}
                >
                  OTHERS
                </div>
                <div
                  style={{
                    height: 30,
                    width: otherBarW,
                    borderRadius: 8,
                    background: 'linear-gradient(90deg, #7F1D1D, #EF4444)',
                  }}
                />
                <div
                  style={{
                    fontFamily: FONT_MONO,
                    fontSize: 22,
                    fontWeight: 700,
                    color: '#FCA5A5',
                    whiteSpace: 'nowrap',
                  }}
                >
                  1,100+ MB
                </div>
              </div>

              <div style={{display: 'flex', alignItems: 'center', gap: 20}}>
                <div
                  style={{
                    width: 170,
                    fontFamily: FONT_MONO,
                    fontSize: 20,
                    fontWeight: 800,
                    color: '#C9A44C',
                    textAlign: 'right',
                  }}
                >
                  SHIV
                </div>
                <div
                  style={{
                    height: 36,
                    width: shivBarW,
                    borderRadius: 8,
                    background: 'linear-gradient(90deg, #9C7D32, #E6C166)',
                    boxShadow: '0 0 28px rgba(201, 164, 76, 0.5)',
                  }}
                />
                <div
                  style={{
                    fontFamily: FONT_MONO,
                    fontSize: 24,
                    fontWeight: 900,
                    color: '#EDE6D6',
                    whiteSpace: 'nowrap',
                  }}
                >
                  ~175 MB
                </div>
              </div>
            </div>
          </div>
        </AbsoluteFill>
      ) : null}
    </Stage>
  );
};
