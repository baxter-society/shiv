use std::sync::Arc;

use fframes::animation::{Easing, KeyFramesAnimation};
use fframes::three_d::{Rgb, vec3};
use fframes::{
    AudioMap, Clip, Duration, FFramesContext, Frame, Overlap, Scene, Svgr, Transform, svgr,
};

use crate::brand::SPRING_SNAPPY;
use crate::stage3d::{CameraPose, MonitorRig};

// --- Act 3: Grazing 3D Macro Velocity (browse.mp4) ---
pub struct MacroVelocity {
    clip: Clip<'static>,
    rig: MonitorRig,
    dist: Arc<KeyFramesAnimation<f32>>,
    az: Arc<KeyFramesAnimation<f32>>,
    el: Arc<KeyFramesAnimation<f32>>,
    tx: Arc<KeyFramesAnimation<f32>>,
    ty: Arc<KeyFramesAnimation<f32>>,
}

impl std::fmt::Debug for MacroVelocity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacroVelocity").finish_non_exhaustive()
    }
}

impl MacroVelocity {
    pub fn new(w: u32, h: u32, on_cpu: bool) -> Self {
        Self {
            clip: Clip::new("browse.mp4", 0.00..3.20),
            rig: MonitorRig::new(w, h, on_cpu, 0xC9A44C),
            dist: Arc::new(fframes::timeline!(
                at 0.00 => 0.85, animate 2.25 => 1.42, Easing::EaseInOut,
                at 0.85 => 3.20, animate 1.42 => 1.28, Easing::Linear,
            )),
            az: Arc::new(fframes::timeline!(
                at 0.00 => 0.85, animate -26.0 => -16.0, Easing::EaseInOut,
                at 0.85 => 3.20, animate -16.0 => -10.0, Easing::Linear,
            )),
            el: Arc::new(fframes::timeline!(
                at 0.00 => 0.85, animate 10.5 => 7.0, Easing::EaseInOut,
            )),
            tx: Arc::new(fframes::timeline!(
                at 0.00 => 0.85, animate 0.02 => 0.06, Easing::EaseInOut,
            )),
            ty: Arc::new(fframes::timeline!(
                at 0.00 => 0.85, animate -0.01 => -0.02, Easing::EaseInOut,
            )),
        }
    }
}

impl Scene for MacroVelocity {
    fn duration(&self) -> Duration<'_> {
        Duration::Seconds(2.8)
    }

    fn overlap(&self) -> Overlap {
        Overlap::Previous(0.4)
    }

    fn audio(&self) -> AudioMap<'_> {
        AudioMap::none()
    }

    fn render_frame<'a>(&'a self, frame: Frame, ctx: &FFramesContext<'a, '_>) -> Svgr<'a> {
        let Some(ui_img) = self.clip.image(&frame, ctx) else {
            return Svgr::empty();
        };
        let pose = CameraPose {
            target: vec3(frame.animate(&self.tx), frame.animate(&self.ty), 0.031),
            distance: frame.animate(&self.dist),
            azimuth_deg: frame.animate(&self.az),
            elevation_deg: frame.animate(&self.el),
            focus_blur: 6.2,
            body_yaw_deg: 2.0,
        };
        let shot = self.rig.render(&ui_img, pose, None);

        svgr!(
            <g opacity={frame.animate(fframes::timeline!(
                at 0.0 => 0.40, animate 0.0 => 1.0, Easing::EaseInOut,
                at 2.80 => 3.20, animate 1.0 => 0.0, Easing::EaseInOut,
            ))}>
                <defs>
                    <linearGradient id="browse-scrim" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stop-color="#070605" stop-opacity="0" />
                        <stop offset="45%" stop-color="#070605" stop-opacity="0.86" />
                        <stop offset="100%" stop-color="#070605" stop-opacity="0.99" />
                    </linearGradient>
                </defs>
                <rect x="0" y="0" width="1920" height="1080" fill="#070605" />
                <image href={shot.href()} x="0" y="0" width="1920" height="1080" />
                <rect x="0" y="700" width="1920" height="380" fill="url(#browse-scrim)" />

                <g transform={frame.animate(fframes::timeline!(
                    at 0.35, animate Transform::translate(0, 28) => Transform::translate(0, 0), SPRING_SNAPPY,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 0.35 => 0.65, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    <text x="136" y="908" font-family="JetBrainsMono NFM" font-size="28" font-weight="700" letter-spacing="4" fill="#C9A44C">
                        "14,169 MODS  ·  INSTANT SCROLL"
                    </text>
                    <text x="136" y="986" font-family="Inter Variable" font-size="72" font-weight="900" letter-spacing="-2" fill="#F4F1EA">
                        "ZERO STUTTER."
                    </text>
                </g>
            </g>
        )
    }
}

// --- Act 4A: Macro Reorder Load Order (installed.mp4) ---
pub struct MacroReorder {
    clip: Clip<'static>,
    rig: MonitorRig,
    dist: Arc<KeyFramesAnimation<f32>>,
    az: Arc<KeyFramesAnimation<f32>>,
    tx: Arc<KeyFramesAnimation<f32>>,
    ty: Arc<KeyFramesAnimation<f32>>,
}

impl std::fmt::Debug for MacroReorder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacroReorder").finish_non_exhaustive()
    }
}

impl MacroReorder {
    pub fn new(w: u32, h: u32, on_cpu: bool) -> Self {
        Self {
            clip: Clip::new("installed.mp4", 0.16..4.19),
            rig: MonitorRig::new(w, h, on_cpu, 0xC9A44C),
            dist: Arc::new(fframes::timeline!(
                at 0.00 => 0.70, animate 2.55 => 2.10, Easing::EaseOut,
                at 0.70 => 2.15, animate 2.10 => 0.96, Easing::EaseInOut,
                at 2.15 => 4.00, animate 0.96 => 0.88, Easing::Linear,
            )),
            az: Arc::new(fframes::timeline!(
                at 0.00 => 0.70, animate -18.0 => -15.0, Easing::EaseOut,
                at 0.70 => 2.30, animate -15.0 => -8.5, Easing::EaseInOut,
                at 2.30 => 4.00, animate -8.5 => -6.5, Easing::Linear,
            )),
            tx: Arc::new(fframes::timeline!(
                at 0.00 => 0.70, animate 0.0 => 0.03, Easing::EaseOut,
                at 0.70 => 2.15, animate 0.03 => 0.07, Easing::EaseInOut,
            )),
            ty: Arc::new(fframes::timeline!(
                at 0.00 => 0.70, animate -0.04 => -0.03, Easing::EaseOut,
                at 0.70 => 2.15, animate -0.03 => -0.02, Easing::EaseInOut,
            )),
        }
    }
}

impl Scene for MacroReorder {
    fn duration(&self) -> Duration<'_> {
        Duration::Seconds(3.6)
    }

    fn overlap(&self) -> Overlap {
        Overlap::Previous(0.4)
    }

    fn audio(&self) -> AudioMap<'_> {
        AudioMap::none()
    }

    fn render_frame<'a>(&'a self, frame: Frame, ctx: &FFramesContext<'a, '_>) -> Svgr<'a> {
        let Some(ui_img) = self.clip.image(&frame, ctx) else {
            return Svgr::empty();
        };
        let pose = CameraPose {
            target: vec3(frame.animate(&self.tx), frame.animate(&self.ty), 0.031),
            distance: frame.animate(&self.dist),
            azimuth_deg: frame.animate(&self.az),
            elevation_deg: 6.5,
            focus_blur: 5.5,
            body_yaw_deg: 2.0,
        };
        let shot = self.rig.render(&ui_img, pose, None);

        svgr!(
            <g opacity={frame.animate(fframes::timeline!(
                at 0.0 => 0.40, animate 0.0 => 1.0, Easing::EaseInOut,
                at 3.60 => 4.00, animate 1.0 => 0.0, Easing::EaseInOut,
            ))}>
                <defs>
                    <linearGradient id="reorder-scrim" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stop-color="#070605" stop-opacity="0" />
                        <stop offset="42%" stop-color="#070605" stop-opacity="0.88" />
                        <stop offset="100%" stop-color="#070605" stop-opacity="0.99" />
                    </linearGradient>
                </defs>
                <rect x="0" y="0" width="1920" height="1080" fill="#070605" />
                <image href={shot.href()} x="0" y="0" width="1920" height="1080" />
                <rect x="0" y="680" width="1920" height="400" fill="url(#reorder-scrim)" />

                <g transform={frame.animate(fframes::timeline!(
                    at 0.55, animate Transform::translate(0, 28) => Transform::translate(0, 0), SPRING_SNAPPY,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 0.55 => 0.85, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    <text x="136" y="908" font-family="JetBrainsMono NFM" font-size="28" font-weight="700" letter-spacing="4" fill="#C9A44C">
                        "INSTALL  ·  TOGGLE  ·  REORDER"
                    </text>
                    <text x="136" y="986" font-family="Inter Variable" font-size="68" font-weight="900" letter-spacing="-2" fill="#F4F1EA">
                        "EVERYTHING YOU EXPECT."
                    </text>
                </g>
            </g>
        )
    }
}

// --- Act 4B: Macro Profiles (profiles.mp4) ---
pub struct MacroProfiles {
    clip: Clip<'static>,
    rig: MonitorRig,
    dist: Arc<KeyFramesAnimation<f32>>,
    az: Arc<KeyFramesAnimation<f32>>,
}

impl std::fmt::Debug for MacroProfiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacroProfiles").finish_non_exhaustive()
    }
}

impl MacroProfiles {
    pub fn new(w: u32, h: u32, on_cpu: bool) -> Self {
        Self {
            clip: Clip::new("profiles.mp4", 0.05..3.19),
            rig: MonitorRig::new(w, h, on_cpu, 0xC9A44C),
            dist: Arc::new(fframes::timeline!(
                at 0.00 => 1.15, animate 1.85 => 1.04, Easing::EaseInOut,
                at 1.15 => 3.10, animate 1.04 => 0.94, Easing::Linear,
            )),
            az: Arc::new(fframes::timeline!(
                at 0.00 => 1.15, animate 20.0 => 9.0, Easing::EaseInOut,
                at 1.15 => 3.10, animate 9.0 => 6.0, Easing::Linear,
            )),
        }
    }
}

impl Scene for MacroProfiles {
    fn duration(&self) -> Duration<'_> {
        Duration::Seconds(2.7)
    }

    fn overlap(&self) -> Overlap {
        Overlap::Previous(0.4)
    }

    fn audio(&self) -> AudioMap<'_> {
        AudioMap::none()
    }

    fn render_frame<'a>(&'a self, frame: Frame, ctx: &FFramesContext<'a, '_>) -> Svgr<'a> {
        let Some(ui_img) = self.clip.image(&frame, ctx) else {
            return Svgr::empty();
        };
        let pose = CameraPose {
            target: vec3(-0.08, 0.06, 0.031),
            distance: frame.animate(&self.dist),
            azimuth_deg: frame.animate(&self.az),
            elevation_deg: 6.0,
            focus_blur: 5.2,
            body_yaw_deg: -2.0,
        };
        let shot = self.rig.render(&ui_img, pose, None);

        svgr!(
            <g opacity={frame.animate(fframes::timeline!(
                at 0.0 => 0.40, animate 0.0 => 1.0, Easing::EaseInOut,
                at 2.70 => 3.10, animate 1.0 => 0.0, Easing::EaseInOut,
            ))}>
                <defs>
                    <linearGradient id="prof-scrim" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stop-color="#070605" stop-opacity="0" />
                        <stop offset="45%" stop-color="#070605" stop-opacity="0.88" />
                        <stop offset="100%" stop-color="#070605" stop-opacity="0.99" />
                    </linearGradient>
                </defs>
                <rect x="0" y="0" width="1920" height="1080" fill="#070605" />
                <image href={shot.href()} x="0" y="0" width="1920" height="1080" />
                <rect x="0" y="700" width="1920" height="380" fill="url(#prof-scrim)" />

                <g transform={frame.animate(fframes::timeline!(
                    at 0.25, animate Transform::translate(0, 26) => Transform::translate(0, 0), SPRING_SNAPPY,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 0.25 => 0.55, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    <text x="1784" y="908" text-anchor="end" font-family="JetBrainsMono NFM" font-size="28" font-weight="700" letter-spacing="4" fill="#C9A44C">
                        "INSTANT LOADOUTS"
                    </text>
                    <text x="1784" y="986" text-anchor="end" font-family="Inter Variable" font-size="68" font-weight="900" letter-spacing="-2" fill="#F4F1EA">
                        "PROFILES IN ONE CLICK."
                    </text>
                </g>
            </g>
        )
    }
}

// --- Act 5: CompLock Performance (+50.2% FPS & Particle Wipe) ---
pub struct MacroCompLock {
    clip: Clip<'static>,
    rig: MonitorRig,
    dist: Arc<KeyFramesAnimation<f32>>,
    az: Arc<KeyFramesAnimation<f32>>,
    tx: Arc<KeyFramesAnimation<f32>>,
    ty: Arc<KeyFramesAnimation<f32>>,
}

impl std::fmt::Debug for MacroCompLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacroCompLock").finish_non_exhaustive()
    }
}

impl MacroCompLock {
    pub fn new(w: u32, h: u32, on_cpu: bool) -> Self {
        Self {
            clip: Clip::new("complock.mp4", 0.00..4.20),
            rig: MonitorRig::new(w, h, on_cpu, 0x5AC8FA),
            dist: Arc::new(fframes::timeline!(
                at 0.00 => 1.35, animate 1.12 => 1.02, Easing::EaseOut,
                at 1.35 => 2.35, animate 1.02 => 0.94, Easing::EaseInOut,
                at 2.35 => 4.20, animate 0.94 => 0.88, Easing::Linear,
            )),
            az: Arc::new(fframes::timeline!(
                at 0.00 => 1.35, animate 16.0 => 12.0, Easing::EaseOut,
                at 1.35 => 2.35, animate 12.0 => -8.0, Easing::EaseInOut,
            )),
            tx: Arc::new(fframes::timeline!(
                at 0.00 => 1.35, animate 0.50 => 0.44, Easing::EaseOut,
                at 1.35 => 2.35, animate 0.44 => -0.06, Easing::EaseInOut,
            )),
            ty: Arc::new(fframes::timeline!(
                at 0.00 => 1.35, animate 0.16 => 0.12, Easing::EaseOut,
                at 1.35 => 2.35, animate 0.12 => -0.04, Easing::EaseInOut,
            )),
        }
    }
}

impl Scene for MacroCompLock {
    fn duration(&self) -> Duration<'_> {
        Duration::Seconds(3.8)
    }

    fn overlap(&self) -> Overlap {
        Overlap::Previous(0.4)
    }

    fn audio(&self) -> AudioMap<'_> {
        AudioMap::none()
    }

    fn render_frame<'a>(&'a self, frame: Frame, ctx: &FFramesContext<'a, '_>) -> Svgr<'a> {
        let Some(ui_img) = self.clip.image(&frame, ctx) else {
            return Svgr::empty();
        };
        let pose = CameraPose {
            target: vec3(frame.animate(&self.tx), frame.animate(&self.ty), 0.031),
            distance: frame.animate(&self.dist),
            azimuth_deg: frame.animate(&self.az),
            elevation_deg: 5.5,
            focus_blur: 5.6,
            body_yaw_deg: 1.5,
        };
        let shot = self.rig.render(&ui_img, pose, None);

        svgr!(
            <g opacity={frame.animate(fframes::timeline!(
                at 0.0 => 0.40, animate 0.0 => 1.0, Easing::EaseInOut,
                at 3.80 => 4.20, animate 1.0 => 0.0, Easing::EaseInOut,
            ))}>
                <defs>
                    <linearGradient id="complock-scrim" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stop-color="#070605" stop-opacity="0" />
                        <stop offset="45%" stop-color="#070605" stop-opacity="0.88" />
                        <stop offset="100%" stop-color="#070605" stop-opacity="0.99" />
                    </linearGradient>
                </defs>
                <rect x="0" y="0" width="1920" height="1080" fill="#070605" />
                <image href={shot.href()} x="0" y="0" width="1920" height="1080" />
                <rect x="0" y="680" width="1920" height="400" fill="url(#complock-scrim)" />

                // Phase A caption (CompLock Config & Mods +50% FPS)
                <g opacity={frame.animate(fframes::timeline!(
                    at 0.15 => 0.42, animate 0.0 => 1.0, Easing::EaseOut,
                    at 1.55 => 1.85, animate 1.0 => 0.0, Easing::EaseIn,
                ))}>
                    <text x="136" y="908" font-family="JetBrainsMono NFM" font-size="28" font-weight="700" letter-spacing="4" fill="#5AC8FA">
                        "COMPLOCK  ·  CONFIG & MODS (+50% FPS)"
                    </text>
                    <text x="136" y="986" font-family="Inter Variable" font-size="72" font-weight="900" letter-spacing="-2" fill="#F4F1EA">
                        "PERFECTLY INTEGRATED."
                    </text>
                </g>

                // Phase B caption (Live before/after wipe)
                <g transform={frame.animate(fframes::timeline!(
                    at 1.95, animate Transform::translate(0, 26) => Transform::translate(0, 0), SPRING_SNAPPY,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 1.95 => 2.25, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    <text x="136" y="908" font-family="JetBrainsMono NFM" font-size="28" font-weight="700" letter-spacing="4" fill="#5AC8FA">
                        "LIVE BEFORE & AFTER"
                    </text>
                    <text x="136" y="986" font-family="Inter Variable" font-size="72" font-weight="900" letter-spacing="-2" fill="#F4F1EA">
                        "SEE WHAT COMPLOCK CHANGES."
                    </text>
                </g>
            </g>
        )
    }
}

// --- Act 6A: Macro 53 Themes + Light Shift with Dynamic Rim Lighting ---
pub struct MacroThemes {
    clip: Clip<'static>,
    rig: MonitorRig,
    dist: Arc<KeyFramesAnimation<f32>>,
    az: Arc<KeyFramesAnimation<f32>>,
    rim_r: Arc<KeyFramesAnimation<f32>>,
    rim_g: Arc<KeyFramesAnimation<f32>>,
    rim_b: Arc<KeyFramesAnimation<f32>>,
}

impl std::fmt::Debug for MacroThemes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacroThemes").finish_non_exhaustive()
    }
}

impl MacroThemes {
    pub fn new(w: u32, h: u32, on_cpu: bool) -> Self {
        Self {
            clip: Clip::new("themes.mp4", 0.15..5.39),
            rig: MonitorRig::new(w, h, on_cpu, 0xA855F7),
            dist: Arc::new(fframes::timeline!(
                at 0.00 => 1.45, animate 1.56 => 1.24, Easing::EaseInOut,
                at 2.10 => 3.15, animate 1.24 => 1.38, Easing::EaseInOut,
                at 3.15 => 5.20, animate 1.38 => 1.32, Easing::Linear,
            )),
            az: Arc::new(fframes::timeline!(
                at 0.00 => 1.45, animate -15.0 => -8.0, Easing::EaseInOut,
                at 1.45 => 5.20, animate -8.0 => -4.0, Easing::Linear,
            )),
            // Sync 3D rim light hue with live themes -> Statlocker mint -> Russian/Chinese typography
            rim_r: Arc::new(fframes::timeline!(
                at 0.00 => 0.70, animate 0.35 => 0.66, Easing::EaseInOut,
                at 0.70 => 1.30, animate 0.66 => 0.17, Easing::EaseInOut,
                at 1.55 => 1.95, animate 0.17 => 0.92, Easing::EaseInOut,
                at 2.00 => 2.40, animate 0.92 => 0.25, Easing::EaseInOut,
            )),
            rim_g: Arc::new(fframes::timeline!(
                at 0.00 => 0.70, animate 0.78 => 0.33, Easing::EaseInOut,
                at 0.70 => 1.30, animate 0.33 => 0.87, Easing::EaseInOut,
                at 1.55 => 1.95, animate 0.87 => 0.84, Easing::EaseInOut,
                at 2.00 => 2.40, animate 0.84 => 0.85, Easing::EaseInOut,
            )),
            rim_b: Arc::new(fframes::timeline!(
                at 0.00 => 0.70, animate 0.98 => 0.97, Easing::EaseInOut,
                at 0.70 => 1.30, animate 0.97 => 0.56, Easing::EaseInOut,
                at 1.55 => 1.95, animate 0.56 => 0.68, Easing::EaseInOut,
                at 2.00 => 2.40, animate 0.68 => 0.52, Easing::EaseInOut,
            )),
        }
    }
}

impl Scene for MacroThemes {
    fn duration(&self) -> Duration<'_> {
        Duration::Seconds(4.8)
    }

    fn overlap(&self) -> Overlap {
        Overlap::Previous(0.4)
    }

    fn audio(&self) -> AudioMap<'_> {
        AudioMap::none()
    }

    fn render_frame<'a>(&'a self, frame: Frame, ctx: &FFramesContext<'a, '_>) -> Svgr<'a> {
        let Some(ui_img) = self.clip.image(&frame, ctx) else {
            return Svgr::empty();
        };
        let accent = Rgb::srgb(
            frame.animate(&self.rim_r),
            frame.animate(&self.rim_g),
            frame.animate(&self.rim_b),
        );
        let pose = CameraPose {
            target: vec3(0.20, 0.12, 0.031),
            distance: frame.animate(&self.dist),
            azimuth_deg: frame.animate(&self.az),
            elevation_deg: 4.5,
            focus_blur: 5.5,
            body_yaw_deg: 2.0,
        };
        let shot = self.rig.render(&ui_img, pose, Some(accent));

        svgr!(
            <g opacity={frame.animate(fframes::timeline!(
                at 0.0 => 0.40, animate 0.0 => 1.0, Easing::EaseInOut,
                at 4.80 => 5.20, animate 1.0 => 0.0, Easing::EaseInOut,
            ))}>
                <defs>
                    <linearGradient id="themes-scrim" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stop-color="#070605" stop-opacity="0" />
                        <stop offset="45%" stop-color="#070605" stop-opacity="0.88" />
                        <stop offset="100%" stop-color="#070605" stop-opacity="0.99" />
                    </linearGradient>
                </defs>
                <rect x="0" y="0" width="1920" height="1080" fill="#070605" />
                <image href={shot.href()} x="0" y="0" width="1920" height="1080" />
                <rect x="0" y="700" width="1920" height="380" fill="url(#themes-scrim)" />

                // Phase A (0.20..2.30 s): 53 themes + dark/light switch
                <g transform={frame.animate(fframes::timeline!(
                    at 0.25, animate Transform::translate(0, 26) => Transform::translate(0, 0), SPRING_SNAPPY,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 0.25 => 0.55, animate 0.0 => 1.0, Easing::EaseOut,
                    at 2.05 => 2.35, animate 1.0 => 0.0, Easing::EaseIn,
                ))}>
                    <text x="136" y="908" font-family="JetBrainsMono NFM" font-size="28" font-weight="700" letter-spacing="4" fill="#2DD4BF">
                        "53 CURATED THEMES"
                    </text>
                    <text x="136" y="986" font-family="Inter Variable" font-size="72" font-weight="900" letter-spacing="-2" fill="#F4F1EA">
                        "BUILT FOR YOUR MOOD."
                    </text>
                </g>

                // Phase B (2.40..5.20 s): Interface typography + Russian & Chinese live switch
                <g transform={frame.animate(fframes::timeline!(
                    at 2.40, animate Transform::translate(0, 26) => Transform::translate(0, 0), SPRING_SNAPPY,
                ))}
                opacity={frame.animate(fframes::timeline!(
                    at 2.40 => 2.75, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    <text x="136" y="908" font-family="JetBrainsMono NFM" font-size="28" font-weight="700" letter-spacing="4" fill="#2DD4BF">
                        "TYPOGRAPHY  ·  8 LANGUAGES"
                    </text>
                    <text x="136" y="986" font-family="Inter Variable" font-size="68" font-weight="900" letter-spacing="-2" fill="#F4F1EA">
                        "YOUR FONT. YOUR LANGUAGE."
                    </text>
                </g>
            </g>
        )
    }
}
