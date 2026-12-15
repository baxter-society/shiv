import React from 'react';
import {interpolate, useCurrentFrame} from 'remotion';
import {KineticLine, StatBadge} from '../components/KineticType';
import {Stage} from '../components/Stage';
import {Window3D} from '../components/Window3D';
import {FONT_MONO, SHOW_PALETTES, ThemePalette, smooth, snap} from '../lib/motion';

// Beat-locked theme milestones aligned with `themes.mp4` (`startFrom={12}`).
const THEME_TIMELINE: Array<{start: number; p: ThemePalette}> = [
  {start: 0, p: SHOW_PALETTES.brass},
  {start: 39, p: SHOW_PALETTES.complock},
  {start: 69, p: SHOW_PALETTES.deadchaps},
  {start: 99, p: SHOW_PALETTES.statlocker},
  {start: 129, p: SHOW_PALETTES.cursedJade},
  {start: 159, p: SHOW_PALETTES.openCode},
  {start: 189, p: SHOW_PALETTES.cursedJade},
  {start: 222, p: SHOW_PALETTES.cursedJadeLight},
];

const activePaletteAt = (frame: number): {palette: ThemePalette; pulse: number} => {
  let chosen = THEME_TIMELINE[0];
  for (const item of THEME_TIMELINE) {
    if (frame >= item.start) {
      chosen = item;
    }
  }
  const dt = frame - chosen.start;
  const pulse =
    chosen.start > 0 && dt >= 0 && dt < 11 ? (1 - dt / 11) * 0.036 : 0;
  return {palette: chosen.p, pulse};
};

export const Beat6Themes: React.FC = () => {
  const frame = useCurrentFrame();
  const {palette, pulse} = activePaletteAt(frame);

  const entry = snap(frame, 0);
  const drift = smooth(frame, 18);

  const winScale = interpolate(entry, [0, 1], [1.0, 1.38]) * (1 + pulse);
  const winX = interpolate(drift, [0, 1], [-145, -108]);
  const winY = interpolate(drift, [0, 1], [-18, -28]);
  const winRotY = interpolate(drift, [0, 1], [-10, -7]);
  const winRotX = 4;

  return (
    <Stage accent={palette.accent} glow={palette.glow}>
      <Window3D
        src="captures/themes.mp4"
        startFrom={12}
        x={winX}
        y={winY}
        scale={winScale}
        rotateX={winRotX}
        rotateY={winRotY}
        originX={74}
        originY={48}
        accent={palette.accent}
      />

      {/* Left contrast scrim while Theme Picker fills center-right */}
      <div
        style={{
          position: 'absolute',
          inset: 0,
          background:
            'linear-gradient(90deg, rgba(7,7,7,0.94) 0%, rgba(7,7,7,0.72) 28%, transparent 55%)',
          pointerEvents: 'none',
        }}
      />

      {/* Left-side moving headline + active theme mood badge */}
      <div
        style={{
          position: 'absolute',
          left: 78,
          top: 230,
          display: 'flex',
          flexDirection: 'column',
          alignItems: 'flex-start',
          gap: 16,
        }}
      >
        <StatBadge frame={frame} delay={4} text="53 Themes" accent={palette.accent} />
        <KineticLine
          frame={frame}
          delay={8}
          text="REFLECT"
          size={92}
          color="#F4F1EA"
          fromX={-90}
          fromY={0}
        />
        <KineticLine
          frame={frame}
          delay={15}
          text="YOUR MOOD."
          size={92}
          color={palette.accent}
          fromX={-90}
          fromY={0}
        />

        {/* Live synced swatch + theme name readout */}
        <div
          style={{
            marginTop: 14,
            display: 'inline-flex',
            alignItems: 'center',
            gap: 14,
            padding: '12px 20px',
            borderRadius: 14,
            backgroundColor: 'rgba(14, 14, 16, 0.88)',
            border: `1.5px solid ${palette.accent}`,
            boxShadow: `0 16px 40px rgba(0,0,0,0.65), 0 0 28px ${palette.glow}`,
          }}
        >
          <div style={{display: 'flex', borderRadius: 6, overflow: 'hidden', border: '1px solid rgba(255,255,255,0.2)'}}>
            {palette.swatches.map((hex, idx) => (
              <div key={idx} style={{width: 14, height: 22, backgroundColor: hex}} />
            ))}
          </div>
          <div style={{fontFamily: FONT_MONO, fontSize: 24, fontWeight: 800, color: '#F4F1EA'}}>
            {palette.name}
          </div>
          <div
            style={{
              fontFamily: FONT_MONO,
              fontSize: 15,
              fontWeight: 700,
              color: palette.accent,
              padding: '4px 10px',
              borderRadius: 6,
              backgroundColor: `${palette.accent}24`,
            }}
          >
            {palette.mode}
          </div>
        </div>
      </div>
    </Stage>
  );
};
