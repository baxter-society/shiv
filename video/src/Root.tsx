import React from 'react';
import {Composition} from 'remotion';
import {FPS, HEIGHT, WIDTH} from './lib/motion';
import {SHOWCASE_DURATION_FRAMES, ShivShowcase} from './ShivShowcase';

export const RemotionRoot: React.FC = () => {
  return (
    <Composition
      id="ShivShowcase"
      component={ShivShowcase}
      durationInFrames={SHOWCASE_DURATION_FRAMES}
      fps={FPS}
      width={WIDTH}
      height={HEIGHT}
    />
  );
};
