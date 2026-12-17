#![allow(clippy::unreadable_literal)]

pub mod brand;
pub mod scenes;
pub mod stage3d;

use fframes::{
    AudioMap, AudioTimestamp::Second, AudioTrack, Color, Duration, FFramesContext, FadeCurve,
    Frame, Scenes, Svgr, Video, svgr,
};

use scenes::{
    cold_open::ColdOpen,
    details::MacroDetails,
    finale::EverywhereFinale,
    macro_shots::{MacroCompLock, MacroProfiles, MacroReorder, MacroThemes, MacroVelocity},
    memory::MemoryContrast,
};

pub const WIDTH: usize = 1920;
pub const HEIGHT: usize = 1080;
pub const FPS: usize = 60;

#[derive(Debug)]
pub struct ShowcaseVideo {
    cold_open: ColdOpen,
    memory: MemoryContrast,
    velocity: MacroVelocity,
    reorder: MacroReorder,
    profiles: MacroProfiles,
    complock: MacroCompLock,
    themes: MacroThemes,
    details: MacroDetails,
    finale: EverywhereFinale,
}

impl ShowcaseVideo {
    pub fn new(on_cpu: bool) -> Self {
        let w = WIDTH as u32;
        let h = HEIGHT as u32;
        Self {
            cold_open: ColdOpen,
            memory: MemoryContrast::new(),
            velocity: MacroVelocity::new(w, h, on_cpu),
            reorder: MacroReorder::new(w, h, on_cpu),
            profiles: MacroProfiles::new(w, h, on_cpu),
            complock: MacroCompLock::new(w, h, on_cpu),
            themes: MacroThemes::new(w, h, on_cpu),
            details: MacroDetails::new(w, h, on_cpu),
            finale: EverywhereFinale,
        }
    }
}

impl Video for ShowcaseVideo {
    const FPS: usize = FPS;
    const WIDTH: usize = WIDTH;
    const HEIGHT: usize = HEIGHT;
    const BACKGROUND_COLOR: Color = Color::BLACK;

    fn duration(&self) -> Duration<'_> {
        Duration::Seconds(35.0)
    }

    fn audio(&self) -> AudioMap<'_> {
        AudioMap::from([AudioTrack::new("music.wav", Second(0.0)..Second(35.0))
            .gain_db(-3.5)
            .fade_in(0.15)
            .fade_out(1.8)
            .fade_curve(FadeCurve::EqualPower)])
    }

    fn define_scenes(&self) -> Scenes<'_> {
        Scenes::from(vec![
            &self.cold_open as &dyn fframes::Scene,
            &self.memory as &dyn fframes::Scene,
            &self.velocity as &dyn fframes::Scene,
            &self.reorder as &dyn fframes::Scene,
            &self.profiles as &dyn fframes::Scene,
            &self.complock as &dyn fframes::Scene,
            &self.themes as &dyn fframes::Scene,
            &self.details as &dyn fframes::Scene,
            &self.finale as &dyn fframes::Scene,
        ])
    }

    fn render_frame<'a>(&'a self, frame: Frame, ctx: &FFramesContext<'a, '_>) -> Svgr<'a> {
        svgr!(
            <svg
                xmlns="http://www.w3.org/2000/svg"
                viewBox="0 0 1920 1080"
                width={ctx.current_video_size.width}
                height={ctx.current_video_size.height}
            >
                {ctx.render_scenes(&frame)}
            </svg>
        )
    }
}
