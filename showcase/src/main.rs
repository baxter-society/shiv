use std::process::ExitCode;

use fframes::cli::{self, clap};
use fframes::{EncoderOptions, MediaDirectory, RenderOptions};
use fframes_skia_renderer::{
    SkiaFFramesRenderer, SkiaPipelineConcurrencyPolicy, SkiaPipelineConfig,
};
use shiv_showcase::{HEIGHT, ShowcaseVideo, WIDTH};

#[derive(Debug, clap::Args)]
struct Args {
    /// Render everything on the CPU (software 3D rasterizer + tiny-skia).
    #[arg(long, global = true)]
    cpu: bool,
}

fn main() -> ExitCode {
    let args = cli::parse::<Args>();
    let media_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("media");
    let directory = MediaDirectory::read_folder(media_dir).expect("showcase/media folder");
    let media = directory.process_media_source().expect("process media");

    let cpu = args.app.cpu;
    let video = ShowcaseVideo::new(cpu);
    let options = RenderOptions {
        media: Some(&media),
        load_system_fonts: true,
        video_encoder_options: EncoderOptions {
            preferred_encoder: Some("libx264"),
            ..Default::default()
        },
        ..Default::default()
    };

    let preview = matches!(args.command, Some(cli::Command::Preview(_)));
    let command = cli::new(&video, options)
        .args(args)
        .preview(fframes_native_player::cli_preview)
        .default_output("out/shiv-showcase-fframes.mp4");
    if cpu || preview {
        return command.run();
    }

    let gpu =
        fframes_skia_renderer::vulkan::SkiaVulkanCtx::new(WIDTH, HEIGHT).expect("GPU context");
    let pipeline = SkiaPipelineConfig {
        concurrency_policy: SkiaPipelineConcurrencyPolicy::MaxPerformance,
        ..Default::default()
    };
    let backend = SkiaFFramesRenderer::new_vulkan(&gpu, pipeline);
    command.backend(backend.expect("skia renderer")).run()
}
