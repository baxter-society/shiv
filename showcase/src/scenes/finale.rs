use fframes::animation::Easing;
use fframes::{AudioMap, Duration, FFramesContext, Frame, Overlap, Scene, Svgr, Transform, svgr};

use crate::brand::{SPRING_CALM, SPRING_SNAPPY, shiv_wordmark};

#[derive(Debug)]
pub struct EverywhereFinale;

impl Scene for EverywhereFinale {
    fn duration(&self) -> Duration<'_> {
        Duration::Seconds(4.6)
    }

    fn overlap(&self) -> Overlap {
        Overlap::Previous(0.4)
    }

    fn audio(&self) -> AudioMap<'_> {
        AudioMap::none()
    }

    fn render_frame<'a>(&'a self, frame: Frame, _ctx: &FFramesContext<'a, '_>) -> Svgr<'a> {
        svgr!(
            <g opacity={frame.animate(fframes::timeline!(
                at 0.0 => 0.40, animate 0.0 => 1.0, Easing::EaseInOut,
            ))}>
                <defs>
                    <radialGradient id="finale-glow" cx="50%" cy="48%" r="55%">
                        <stop offset="0%" stop-color="#C9A44C" stop-opacity="0.22" />
                        <stop offset="60%" stop-color="#1E1710" stop-opacity="0.06" />
                        <stop offset="100%" stop-color="#080706" stop-opacity="0" />
                    </radialGradient>
                </defs>

                <rect x="0" y="0" width="1920" height="1080" fill="#080706" />
                <ellipse cx="960" cy="520" rx="860" ry="460" fill="url(#finale-glow)" />

                // Part A (0.20..2.30 s): Cross-platform trio along one clean architectural baseline
                <g opacity={frame.animate(fframes::timeline!(
                    at 2.05 => 2.40, animate 1.0 => 0.0, Easing::EaseInOut,
                ))}>
                    <text
                        x="960"
                        y="286"
                        text-anchor="middle"
                        font-family="JetBrainsMono NFM"
                        font-size="26"
                        font-weight="700"
                        letter-spacing="4"
                        fill="#C9A44C"
                        opacity={frame.animate(fframes::timeline!(
                            at 0.15 => 0.40, animate 0.0 => 1.0, Easing::EaseOut,
                        ))}
                    >
                        "NATIVE ON EVERY DESKTOP"
                    </text>

                    // Card 1: First-class Linux
                    <g transform={frame.animate(fframes::timeline!(
                        at 0.25, animate Transform::translate(0, 36) => Transform::translate(0, 0), SPRING_SNAPPY,
                    ))}
                    opacity={frame.animate(fframes::timeline!(
                        at 0.25 => 0.50, animate 0.0 => 1.0, Easing::EaseOut,
                    ))}>
                        <rect x="160" y="360" width="500" height="310" rx="20" fill="#13110E" stroke="#C9A44C" stroke-width="2" />
                        <path d="M214 434 L232 450 L214 466 M240 470 L264 470" stroke="#C9A44C" stroke-width="4" stroke-linecap="round" stroke-linejoin="round" fill="none" />
                        <text x="204" y="544" font-family="Inter Variable" font-size="32" font-weight="700" fill="#A69F90">"FIRST-CLASS"</text>
                        <text x="204" y="608" font-family="Inter Variable" font-size="56" font-weight="900" letter-spacing="-2" fill="#C9A44C">"LINUX."</text>
                    </g>

                    // Card 2: Even macOS works
                    <g transform={frame.animate(fframes::timeline!(
                        at 0.65, animate Transform::translate(0, 36) => Transform::translate(0, 0), SPRING_SNAPPY,
                    ))}
                    opacity={frame.animate(fframes::timeline!(
                        at 0.65 => 0.90, animate 0.0 => 1.0, Easing::EaseOut,
                    ))}>
                        <rect x="710" y="360" width="500" height="310" rx="20" fill="#121110" stroke="#363128" stroke-width="1.5" />
                        <rect x="756" y="424" width="44" height="40" rx="8" fill="none" stroke="#EDE6D6" stroke-width="3" />
                        <path d="M778 424 C775 438 775 450 778 464 M767 450 C773 456 783 456 789 450" stroke="#EDE6D6" stroke-width="2.5" stroke-linecap="round" fill="none" />
                        <text x="754" y="544" font-family="Inter Variable" font-size="32" font-weight="700" fill="#A69F90">"EVEN macOS"</text>
                        <text x="754" y="608" font-family="Inter Variable" font-size="56" font-weight="900" letter-spacing="-2" fill="#EDE6D6">"WORKS."</text>
                    </g>

                    // Card 3: And yes, Windows too
                    <g transform={frame.animate(fframes::timeline!(
                        at 1.05, animate Transform::translate(0, 36) => Transform::translate(0, 0), SPRING_SNAPPY,
                    ))}
                    opacity={frame.animate(fframes::timeline!(
                        at 1.05 => 1.30, animate 0.0 => 1.0, Easing::EaseOut,
                    ))}>
                        <rect x="1260" y="360" width="500" height="310" rx="20" fill="#121110" stroke="#363128" stroke-width="1.5" />
                        <g fill="#7DD3FC">
                            <rect x="1306" y="424" width="19" height="19" rx="2" />
                            <rect x="1329" y="424" width="19" height="19" rx="2" />
                            <rect x="1306" y="447" width="19" height="19" rx="2" />
                            <rect x="1329" y="447" width="19" height="19" rx="2" />
                        </g>
                        <text x="1304" y="544" font-family="Inter Variable" font-size="32" font-weight="700" fill="#A69F90">"AND YES,"</text>
                        <text x="1304" y="608" font-family="Inter Variable" font-size="50" font-weight="900" letter-spacing="-2" fill="#7DD3FC">"WINDOWS TOO."</text>
                    </g>
                </g>

                // Part B (2.35..5.00 s): Sculptural SHIV wordmark + Download now
                <g transform={frame.animate(fframes::timeline!(
                    at 2.35, animate Transform::translate(0, 32) => Transform::translate(0, 0), SPRING_CALM,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 2.35 => 2.70, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    {shiv_wordmark(960.0, 360.0, 440.0)}

                    <text
                        x="960"
                        y="565"
                        text-anchor="middle"
                        font-family="Inter Variable"
                        font-size="92"
                        font-weight="900"
                        letter-spacing="-3"
                        fill="#F4F1EA"
                    >
                        "DOWNLOAD NOW."
                    </text>

                    <rect x="755" y="616" width="410" height="68" rx="34" fill="#C9A44C" />
                    <text
                        x="960"
                        y="660"
                        text-anchor="middle"
                        font-family="JetBrainsMono NFM"
                        font-size="28"
                        font-weight="800"
                        letter-spacing="3"
                        fill="#0D0C0B"
                    >
                        "STARTS AT 22 MB"
                    </text>

                    <text
                        x="960"
                        y="742"
                        text-anchor="middle"
                        font-family="JetBrainsMono NFM"
                        font-size="20"
                        font-weight="700"
                        letter-spacing="4"
                        fill="#A69F90"
                    >
                        "LINUX  ·  macOS  ·  WINDOWS"
                    </text>
                </g>
            </g>
        )
    }
}
