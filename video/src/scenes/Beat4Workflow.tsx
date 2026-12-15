import React from 'react';
import {interpolate, useCurrentFrame} from 'remotion';
import {KineticLine, StatBadge} from '../components/KineticType';
import {Stage} from '../components/Stage';
import {Window3D} from '../components/Window3D';
import {SHOW_PALETTES, smooth, snap} from '../lib/motion';

const CUT_FRAME = 152;

export const Beat4Workflow: React.FC = () => {
  const frame = useCurrentFrame();
  const palette = SHOW_PALETTES.brass;
  const isProfiles = frame >= CUT_FRAME;

  // Sub-beat 1: Installed Mods (0..32) -> Reorder Load Order Dialog (32..152)
  const instIn = snap(frame, 0);
  const modalZoom = smooth(frame, 34);
  const instScale = interpolate(instIn, [0, 1], [0.94, 1.08]) + modalZoom * 0.14;
  const instX = interpolate(modalZoom, [0, 1], [190, 0]);
  const instY = interpolate(modalZoom, [0, 1], [12, -26]);
  const instRotY = interpolate(modalZoom, [0, 1], [-11, -3]);

  const phase1Out = interpolate(frame, [30, 42], [1, 0], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });
  const expectIn = interpolate(frame, [40, 50], [0, 1], {
    extrapolateLeft: 'clamp',
    extrapolateRight: 'clamp',
  });

  // Sub-beat 2: Profiles (152..240)
  const profFrame = frame - CUT_FRAME;
  const profIn = snap(profFrame, 0);
  const profZoom = smooth(profFrame, 24);
  const profScale = interpolate(profIn, [0, 1], [0.94, 1.14]) + profZoom * 0.12;
  const profX = interpolate(profZoom, [0, 1], [-200, -230]);
  const profRotY = interpolate(profZoom, [0, 1], [13, 8]);

  return (
    <Stage
      accent={palette.accent}
      glow={palette.glow}
      flashOpacity={interpolate(frame, [CUT_FRAME - 1, CUT_FRAME, CUT_FRAME + 6], [0, 0.25, 0], {
        extrapolateLeft: 'clamp',
        extrapolateRight: 'clamp',
      })}
    >
      {!isProfiles ? (
        <>
          <Window3D
            src="captures/installed.mp4"
            startFrom={16}
            x={instX}
            y={instY}
            scale={instScale}
            rotateX={4}
            rotateY={instRotY}
            originX={50}
            originY={48}
            accent={palette.accent}
            sheenProgress={interpolate(frame, [8, 56], [0, 1], {
              extrapolateLeft: 'clamp',
              extrapolateRight: 'clamp',
            })}
          />
          {/* Left scrim during initial card toggle (0..38) */}
          <div
            style={{
              position: 'absolute',
              inset: 0,
              background:
                'linear-gradient(90deg, rgba(7,7,7,0.92) 0%, rgba(7,7,7,0.72) 28%, transparent 54%)',
              opacity: phase1Out,
              pointerEvents: 'none',
            }}
          />
          {/* Bottom scrim while Reorder modal is open in center (38..152) */}
          <div
            style={{
              position: 'absolute',
              inset: 0,
              background:
                'linear-gradient(0deg, rgba(7,7,7,0.95) 0%, rgba(7,7,7,0.72) 19%, transparent 38%)',
              opacity: expectIn,
              pointerEvents: 'none',
            }}
          />

          {/* Initial Left Copy: INSTALL. TOGGLE. */}
          {phase1Out > 0.01 ? (
            <div
              style={{
                position: 'absolute',
                left: 76,
                top: 250,
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'flex-start',
                gap: 16,
                opacity: phase1Out,
              }}
            >
              <StatBadge frame={frame} delay={2} text="Mod Control" accent={palette.accent} />
              <KineticLine frame={frame} delay={4} text="INSTALL." size={94} color="#F4F1EA" fromX={-90} fromY={0} />
              <KineticLine frame={frame} delay={12} text="TOGGLE." size={94} color={palette.accent} fromX={-90} fromY={0} />
              <KineticLine frame={frame} delay={20} text="REORDER." size={94} color="#F4F1EA" fromX={-90} fromY={0} />
            </div>
          ) : null}

          {/* Centered Bottom Headline when Reorder Load Order dialog pops open */}
          {expectIn > 0.01 ? (
            <div
              style={{
                position: 'absolute',
                left: 0,
                right: 0,
                bottom: 42,
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                gap: 12,
                opacity: expectIn,
              }}
            >
              <StatBadge frame={frame} delay={42} text="Install · Toggle · Reorder" accent={palette.accent} />
              <KineticLine
                frame={frame}
                delay={46}
                text="EVERYTHING YOU EXPECT."
                size={74}
                color="#F4F1EA"
                align="center"
                fromY={34}
              />
            </div>
          ) : null}
        </>
      ) : (
        <>
          <Window3D
            src="captures/profiles.mp4"
            x={profX}
            y={12}
            scale={profScale}
            rotateX={4}
            rotateY={profRotY}
            originX={48}
            originY={56}
            accent={palette.accent}
            sheenProgress={interpolate(profFrame, [8, 56], [0, 1], {
              extrapolateLeft: 'clamp',
              extrapolateRight: 'clamp',
            })}
          />
          <div
            style={{
              position: 'absolute',
              inset: 0,
              background:
                'linear-gradient(270deg, rgba(7,7,7,0.92) 0%, rgba(7,7,7,0.72) 28%, transparent 54%)',
              pointerEvents: 'none',
            }}
          />
          <div
            style={{
              position: 'absolute',
              right: 76,
              top: 260,
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'flex-end',
              gap: 16,
            }}
          >
            <StatBadge frame={profFrame} delay={4} text="Loadouts" accent={palette.accent} />
            <KineticLine
              frame={profFrame}
              delay={8}
              text="PROFILES."
              size={96}
              color="#F4F1EA"
              align="right"
              fromX={90}
              fromY={0}
            />
            <KineticLine
              frame={profFrame}
              delay={20}
              text="ONE CLICK."
              size={84}
              color={palette.accent}
              align="right"
              fromX={90}
              fromY={0}
            />
          </div>
        </>
      )}
    </Stage>
  );
};
