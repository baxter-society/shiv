use std::sync::Arc;

use fframes::animation::{Easing, KeyFramesAnimation};
use fframes::{
    AudioMap, Clip, Duration, FFramesContext, FFramesSyncedVideoFrame, Frame, Overlap, Scene, Svgr,
    svgr,
};

use crate::stage3d::GalleryRig;

/// Act 6B: Continuous 3-panel 3D arc flyover across Repair, Integrations (Discord + Trackers),
/// and live Visible Sections toggles — zero flash cuts.
pub struct MacroDetails {
    repair_clip: Clip<'static>,
    integrations_clip: Clip<'static>,
    visibility_clip: Clip<'static>,
    rig: GalleryRig,
    cam_x: Arc<KeyFramesAnimation<f32>>,
    cam_dist: Arc<KeyFramesAnimation<f32>>,
    cam_az: Arc<KeyFramesAnimation<f32>>,
    focus_z: Arc<KeyFramesAnimation<f32>>,
}

impl std::fmt::Debug for MacroDetails {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MacroDetails").finish_non_exhaustive()
    }
}

impl MacroDetails {
    pub fn new(w: u32, h: u32, on_cpu: bool) -> Self {
        Self {
            // Scene effective render window: 0.00..7.90 s (~2.5 s per station so every caption & toggle reads calmly)
            repair_clip: Clip::new("repair.mp4", 0.00..3.18),
            integrations_clip: Clip::new("integrations.mp4", 0.10..4.18).at(1.80),
            visibility_clip: Clip::new("visibility.mp4", 0.15..4.18).at(3.75),
            rig: GalleryRig::new(w, h, on_cpu),
            cam_x: Arc::new(fframes::timeline!(
                at 0.00 => 2.15, animate -2.28 => -2.28, Easing::Linear,
                at 2.15 => 2.95, animate -2.28 => 0.0, Easing::EaseInOut,
                at 2.95 => 4.95, animate 0.0 => 0.0, Easing::Linear,
                at 4.95 => 5.75, animate 0.0 => 2.14, Easing::EaseInOut,
                at 5.75 => 7.90, animate 2.14 => 2.14, Easing::Linear,
            )),
            cam_dist: Arc::new(fframes::timeline!(
                at 0.00 => 2.15, animate 1.38 => 1.24, Easing::EaseOut,
                at 2.15 => 2.55, animate 1.24 => 1.66, Easing::EaseInOut,
                at 2.55 => 2.95, animate 1.66 => 1.40, Easing::EaseInOut,
                at 2.95 => 4.95, animate 1.40 => 1.34, Easing::Linear,
                at 4.95 => 5.35, animate 1.34 => 1.98, Easing::EaseInOut,
                at 5.35 => 5.75, animate 1.98 => 1.84, Easing::EaseInOut,
                at 5.75 => 7.90, animate 1.84 => 1.78, Easing::Linear,
            )),
            cam_az: Arc::new(fframes::timeline!(
                at 0.00 => 2.15, animate 14.0 => 9.0, Easing::EaseOut,
                at 2.15 => 2.95, animate 9.0 => 0.0, Easing::EaseInOut,
                at 4.95 => 5.75, animate 0.0 => -10.0, Easing::EaseInOut,
            )),
            focus_z: Arc::new(fframes::timeline!(
                at 0.00 => 2.15, animate 0.25 => 0.25, Easing::Linear,
                at 2.15 => 2.95, animate 0.25 => 0.03, Easing::EaseInOut,
                at 4.95 => 5.75, animate 0.03 => 0.25, Easing::EaseInOut,
            )),
        }
    }
}

impl Scene for MacroDetails {
    fn duration(&self) -> Duration<'_> {
        Duration::Seconds(7.5)
    }

    fn overlap(&self) -> Overlap {
        Overlap::Previous(0.4)
    }

    fn audio(&self) -> AudioMap<'_> {
        AudioMap::none()
    }

    fn render_frame<'a>(&'a self, frame: Frame, ctx: &FFramesContext<'a, '_>) -> Svgr<'a> {
        let fallback_left = frame.video_frame_at(ctx, "repair.mp4", 1.8, None);
        let img_repair = self
            .repair_clip
            .image(&frame, ctx)
            .or_else(|| fallback_left.map(|f| f.into_image()));

        let fallback_mid = frame.video_frame_at(ctx, "integrations.mp4", 0.8, None);
        let img_int = self
            .integrations_clip
            .image(&frame, ctx)
            .or_else(|| fallback_mid.map(|f| f.into_image()));

        let fallback_right = frame.video_frame_at(ctx, "visibility.mp4", 1.5, None);
        let img_vis = self
            .visibility_clip
            .image(&frame, ctx)
            .or_else(|| fallback_right.map(|f| f.into_image()));

        let (Some(i0), Some(i1), Some(i2)) = (img_repair, img_int, img_vis) else {
            return Svgr::empty();
        };

        let shot = self.rig.render(
            [&i0, &i1, &i2],
            frame.animate(&self.cam_x),
            frame.animate(&self.cam_dist),
            frame.animate(&self.cam_az),
            frame.animate(&self.focus_z),
        );

        svgr!(
            <g opacity={frame.animate(fframes::timeline!(
                at 0.0 => 0.40, animate 0.0 => 1.0, Easing::EaseInOut,
                at 7.50 => 7.90, animate 1.0 => 0.0, Easing::EaseInOut,
            ))}>
                <defs>
                    <linearGradient id="details-scrim" x1="0" y1="0" x2="0" y2="1">
                        <stop offset="0%" stop-color="#070605" stop-opacity="0" />
                        <stop offset="45%" stop-color="#070605" stop-opacity="0.88" />
                        <stop offset="100%" stop-color="#070605" stop-opacity="0.99" />
                    </linearGradient>
                </defs>
                <rect x="0" y="0" width="1920" height="1080" fill="#070605" />
                <image href={shot.href()} x="0" y="0" width="1920" height="1080" />
                <rect x="0" y="700" width="1920" height="380" fill="url(#details-scrim)" />

                // Panel 1 caption: Auto-Repair (0.15..2.30 s)
                <g opacity={frame.animate(fframes::timeline!(
                    at 0.15 => 0.45, animate 0.0 => 1.0, Easing::EaseOut,
                    at 2.00 => 2.35, animate 1.0 => 0.0, Easing::EaseIn,
                ))}>
                    <text x="960" y="908" text-anchor="middle" font-family="JetBrainsMono NFM" font-size="28" font-weight="700" letter-spacing="4" fill="#C9A44C">
                        "AUTO-REPAIR"
                    </text>
                    <text x="960" y="986" text-anchor="middle" font-family="Inter Variable" font-size="68" font-weight="900" letter-spacing="-2" fill="#F4F1EA">
                        "FIX BROKEN MODS IN ONE CLICK."
                    </text>
                </g>

                // Panel 2 caption: Discord RPC + Profile Trackers (2.45..5.10 s)
                <g opacity={frame.animate(fframes::timeline!(
                    at 2.45 => 2.80, animate 0.0 => 1.0, Easing::EaseOut,
                    at 4.75 => 5.10, animate 1.0 => 0.0, Easing::EaseIn,
                ))}>
                    <text x="960" y="908" text-anchor="middle" font-family="JetBrainsMono NFM" font-size="28" font-weight="700" letter-spacing="4" fill="#818CF8">
                        "DISCORD RPC  ·  PLAYER TRACKERS"
                    </text>
                    <text x="960" y="986" text-anchor="middle" font-family="Inter Variable" font-size="66" font-weight="900" letter-spacing="-2" fill="#F4F1EA">
                        "BUILT FOR YOUR SETUP."
                    </text>
                </g>

                // Panel 3 caption: Hide What You Don't Need (5.20..7.90 s)
                <g opacity={frame.animate(fframes::timeline!(
                    at 5.20 => 5.55, animate 0.0 => 1.0, Easing::EaseOut,
                ))}>
                    <text x="960" y="908" text-anchor="middle" font-family="JetBrainsMono NFM" font-size="28" font-weight="700" letter-spacing="4" fill="#38BDF8">
                        "CUSTOM SIDEBAR VISIBILITY"
                    </text>
                    <text x="960" y="986" text-anchor="middle" font-family="Inter Variable" font-size="68" font-weight="900" letter-spacing="-2" fill="#F4F1EA">
                        "HIDE WHAT YOU DON'T NEED."
                    </text>
                </g>
            </g>
        )
    }
}
