use std::sync::Arc;

use fframes::animation::{Easing, KeyFramesAnimation};
use fframes::{AudioMap, Duration, FFramesContext, Frame, Overlap, Scene, Svgr, Transform, svgr};

use crate::brand::{SPRING_CALM, SPRING_SNAPPY};

pub struct MemoryContrast {
    mb_timeline: Arc<KeyFramesAnimation<f32>>,
    red_bar_w: Arc<KeyFramesAnimation<f32>>,
    gold_bar_w: Arc<KeyFramesAnimation<f32>>,
}

impl std::fmt::Debug for MemoryContrast {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MemoryContrast").finish_non_exhaustive()
    }
}

impl Default for MemoryContrast {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryContrast {
    pub fn new() -> Self {
        Self {
            mb_timeline: Arc::new(fframes::timeline!(
                at 0.18 => 1.24, animate 140.0 => 1218.0, Easing::EaseOut,
            )),
            red_bar_w: Arc::new(fframes::timeline!(
                at 0.18 => 1.24, animate 40.0 => 1040.0, Easing::EaseOut,
                at 1.38 => 1.70, animate 1040.0 => 820.0, Easing::EaseInOut,
            )),
            gold_bar_w: Arc::new(fframes::timeline!(
                at 1.40, animate 1.0 => 165.0, SPRING_CALM,
            )),
        }
    }
}

impl Scene for MemoryContrast {
    fn duration(&self) -> Duration<'_> {
        Duration::Seconds(2.8)
    }

    fn overlap(&self) -> Overlap {
        Overlap::Previous(0.4)
    }

    fn audio(&self) -> AudioMap<'_> {
        AudioMap::none()
    }

    fn render_frame<'a>(&'a self, frame: Frame, _ctx: &FFramesContext<'a, '_>) -> Svgr<'a> {
        let mb = frame.animate(&self.mb_timeline).round() as u32;
        let mb_label = format!("OTHER MOD MANAGERS  ·  {mb} MB");
        let red_w = frame.animate(&self.red_bar_w).max(1.0);
        let gold_w = frame.animate(&self.gold_bar_w).max(1.0);

        svgr!(
            <g opacity={frame.animate(fframes::timeline!(
                at 0.0 => 0.38, animate 0.0 => 1.0, Easing::EaseInOut,
                at 2.80 => 3.20, animate 1.0 => 0.0, Easing::EaseInOut,
            ))}>
                <defs>
                    <radialGradient id="mem-glow" cx="50%" cy="48%" r="58%">
                        <stop offset="0%" stop-color="#C9A44C" stop-opacity="0.16" />
                        <stop offset="60%" stop-color="#1E1710" stop-opacity="0.06" />
                        <stop offset="100%" stop-color="#080706" stop-opacity="0" />
                    </radialGradient>
                    <linearGradient id="mem-red-grad" x1="0" y1="0" x2="1" y2="0">
                        <stop offset="0%" stop-color="#5B1618" />
                        <stop offset="100%" stop-color="#DC3E42" />
                    </linearGradient>
                    <linearGradient id="mem-gold-grad" x1="0" y1="0" x2="1" y2="0">
                        <stop offset="0%" stop-color="#9B7B32" />
                        <stop offset="100%" stop-color="#E7C266" />
                    </linearGradient>
                </defs>

                <rect x="0" y="0" width="1920" height="1080" fill="#080706" />
                <ellipse cx="960" cy="520" rx="860" ry="460" fill="url(#mem-glow)" />

                // Phase 1 counter + crimson bar that yields cleanly at SLICE_AT (no confetti/flashes)
                <g transform={frame.animate(fframes::timeline!(
                    at 1.38 => 1.72, animate Transform::translate(0, 0) => Transform::translate(0, 210), Easing::EaseInOut,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 0.12 => 0.32, animate 0.0 => 1.0, Easing::EaseOut,
                    at 1.38 => 1.70, animate 1.0 => 0.45, Easing::EaseInOut,
                ))}>
                    <text
                        x="440"
                        y="490"
                        font-family="JetBrainsMono NFM"
                        font-size="24"
                        font-weight="700"
                        letter-spacing="3"
                        fill="#A69F90"
                    >
                        {mb_label}
                    </text>
                    <rect x="440" y="514" width={red_w} height="22" rx="6" fill="url(#mem-red-grad)" />
                </g>

                // Phase 2 hero headline & compact gold bar anchored cleanly above comparison
                <g transform={frame.animate(fframes::timeline!(
                    at 1.38, animate Transform::translate(0, 44) => Transform::translate(0, 0), SPRING_SNAPPY,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 1.38 => 1.62, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    <text
                        x="960"
                        y="445"
                        text-anchor="middle"
                        font-family="Inter Variable"
                        font-size="136"
                        font-weight="900"
                        letter-spacing="-4"
                        fill="#F4F1EA"
                    >
                        "4× LESS MEMORY."
                    </text>
                    <text
                        x="960"
                        y="520"
                        text-anchor="middle"
                        font-family="JetBrainsMono NFM"
                        font-size="30"
                        font-weight="700"
                        letter-spacing="4"
                        fill="#C9A44C"
                    >
                        "THAN OTHER MOD MANAGERS"
                    </text>
                </g>

                <g opacity={frame.animate(fframes::timeline!(
                    at 1.42 => 1.64, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    <rect x="440" y="772" width={gold_w} height="30" rx="7" fill="url(#mem-gold-grad)" />
                    <text
                        x="632"
                        y="796"
                        font-family="JetBrainsMono NFM"
                        font-size="24"
                        font-weight="800"
                        fill="#EDE6D6"
                    >
                        "SHIV  ·  ~175 MB"
                    </text>
                </g>
            </g>
        )
    }
}
