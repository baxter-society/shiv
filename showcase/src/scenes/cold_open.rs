use fframes::animation::Easing;
use fframes::{AudioMap, Duration, FFramesContext, Frame, Overlap, Scene, Svgr, Transform, svgr};

use crate::brand::{SPRING_SNAPPY, shiv_mark};

#[derive(Debug)]
pub struct ColdOpen;

impl Scene for ColdOpen {
    fn duration(&self) -> Duration<'_> {
        Duration::Seconds(2.4)
    }

    fn overlap(&self) -> Overlap {
        Overlap::Previous(0.0)
    }

    fn audio(&self) -> AudioMap<'_> {
        AudioMap::none()
    }

    fn render_frame<'a>(&'a self, frame: Frame, _ctx: &FFramesContext<'a, '_>) -> Svgr<'a> {
        svgr!(
            <g opacity={frame.animate(fframes::timeline!(
                at 1.98 => 2.40, animate 1.0 => 0.0, Easing::EaseInOut,
            ))}>
                <defs>
                    <radialGradient id="cold-open-glow" cx="50%" cy="46%" r="54%">
                        <stop offset="0%" stop-color="#C9A44C" stop-opacity="0.20" />
                        <stop offset="55%" stop-color="#221B11" stop-opacity="0.06" />
                        <stop offset="100%" stop-color="#080706" stop-opacity="0" />
                    </radialGradient>
                </defs>
                <rect x="0" y="0" width="1920" height="1080" fill="#080706" />
                <ellipse cx="960" cy="496" rx="780" ry="430" fill="url(#cold-open-glow)" />

                <g transform={frame.animate(fframes::timeline!(
                    at 0.0, animate Transform::translate(0, 32) => Transform::translate(0, 0), SPRING_SNAPPY,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 0.0 => 0.25, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    {shiv_mark(894.0, 282.0, 1.1)}
                </g>

                // Subtle brass hairline separating mark and headline
                <line
                    x1="890"
                    y1="448"
                    x2="1030"
                    y2="448"
                    stroke="#C9A44C"
                    stroke-width="2"
                    stroke-opacity={frame.animate(fframes::timeline!(
                        at 0.14 => 0.45, animate 0.0 => 0.55, Easing::EaseOut,
                    ))}
                />

                <g transform={frame.animate(fframes::timeline!(
                    at 0.15, animate Transform::translate(0, 30) => Transform::translate(0, 0), SPRING_SNAPPY,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 0.15 => 0.40, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    <text
                        x="960"
                        y="565"
                        text-anchor="middle"
                        font-family="Inter Variable"
                        font-size="116"
                        font-weight="800"
                        letter-spacing="-3"
                        fill="#F4F1EA"
                    >
                        "OPENS IN 45 MS."
                    </text>
                </g>

                <g transform={frame.animate(fframes::timeline!(
                    at 0.28, animate Transform::translate(0, 20) => Transform::translate(0, 0), SPRING_SNAPPY,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 0.28 => 0.56, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    <text
                        x="960"
                        y="642"
                        text-anchor="middle"
                        font-family="JetBrainsMono NFM"
                        font-size="28"
                        font-weight="700"
                        letter-spacing="4"
                        fill="#C9A44C"
                    >
                        "UP TO 11× FASTER  ·  45 MS VS 203–529 MS"
                    </text>
                </g>
            </g>
        )
    }
}
