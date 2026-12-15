import React from 'react';
import {TransitionSeries, springTiming} from '@remotion/transitions';
import {slide} from '@remotion/transitions/slide';
import {wipe} from '@remotion/transitions/wipe';
import {Beat1Launch} from './scenes/Beat1Launch';
import {Beat2MemorySmash} from './scenes/Beat2MemorySmash';
import {Beat3BrowseSpeed} from './scenes/Beat3BrowseSpeed';
import {Beat4Workflow} from './scenes/Beat4Workflow';
import {Beat5CompLock} from './scenes/Beat5CompLock';
import {Beat6Themes} from './scenes/Beat6Themes';
import {Beat7FeatureFlashes} from './scenes/Beat7FeatureFlashes';
import {Beat8PlatformsDownload} from './scenes/Beat8PlatformsDownload';

const TRANSITION_FRAMES = 12;

const snappyTiming = springTiming({
  config: {damping: 20, stiffness: 280},
  durationInFrames: TRANSITION_FRAMES,
});

const BEAT_DURATIONS = [105, 135, 185, 240, 200, 245, 220, 250] as const;

export const SHOWCASE_DURATION_FRAMES =
  BEAT_DURATIONS.reduce((sum, d) => sum + d, 0) - (BEAT_DURATIONS.length - 1) * TRANSITION_FRAMES;

export const ShivShowcase: React.FC = () => {
  return (
    <TransitionSeries>
      <TransitionSeries.Sequence durationInFrames={BEAT_DURATIONS[0]}>
        <Beat1Launch />
      </TransitionSeries.Sequence>

      <TransitionSeries.Transition
        presentation={slide({direction: 'from-bottom'})}
        timing={snappyTiming}
      />

      <TransitionSeries.Sequence durationInFrames={BEAT_DURATIONS[1]}>
        <Beat2MemorySmash />
      </TransitionSeries.Sequence>

      <TransitionSeries.Transition
        presentation={wipe({direction: 'from-left'})}
        timing={snappyTiming}
      />

      <TransitionSeries.Sequence durationInFrames={BEAT_DURATIONS[2]}>
        <Beat3BrowseSpeed />
      </TransitionSeries.Sequence>

      <TransitionSeries.Transition
        presentation={slide({direction: 'from-right'})}
        timing={snappyTiming}
      />

      <TransitionSeries.Sequence durationInFrames={BEAT_DURATIONS[3]}>
        <Beat4Workflow />
      </TransitionSeries.Sequence>

      <TransitionSeries.Transition
        presentation={wipe({direction: 'from-bottom-left'})}
        timing={snappyTiming}
      />

      <TransitionSeries.Sequence durationInFrames={BEAT_DURATIONS[4]}>
        <Beat5CompLock />
      </TransitionSeries.Sequence>

      <TransitionSeries.Transition
        presentation={slide({direction: 'from-left'})}
        timing={snappyTiming}
      />

      <TransitionSeries.Sequence durationInFrames={BEAT_DURATIONS[5]}>
        <Beat6Themes />
      </TransitionSeries.Sequence>

      <TransitionSeries.Transition
        presentation={wipe({direction: 'from-right'})}
        timing={snappyTiming}
      />

      <TransitionSeries.Sequence durationInFrames={BEAT_DURATIONS[6]}>
        <Beat7FeatureFlashes />
      </TransitionSeries.Sequence>

      <TransitionSeries.Transition
        presentation={slide({direction: 'from-bottom'})}
        timing={snappyTiming}
      />

      <TransitionSeries.Sequence durationInFrames={BEAT_DURATIONS[7]}>
        <Beat8PlatformsDownload />
      </TransitionSeries.Sequence>
    </TransitionSeries>
  );
};
