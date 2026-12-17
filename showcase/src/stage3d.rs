use fframes::media::ImageData;
use fframes::three_d::{
    Camera, Environment, Geometry, Light, Material, Node, NodeId, Renderer, Rgb, Scene, Texture,
    ToneMapping, Vec3, deg, euler, vec3,
};

/// Poses the 3D monitor rig for a single frame.
#[derive(Clone, Copy, Debug)]
pub struct CameraPose {
    pub target: Vec3,
    pub distance: f32,
    pub azimuth_deg: f32,
    pub elevation_deg: f32,
    pub focus_blur: f32,
    pub body_yaw_deg: f32,
}

/// Reusable 16:9 dark anodized monitor slab with subtle metallic inlay and rim lights.
pub struct MonitorRig {
    scene: Scene,
    body: NodeId,
    screen: NodeId,
    trim: NodeId,
    rim_light: NodeId,
    renderer: Renderer,
}

impl std::fmt::Debug for MonitorRig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MonitorRig").finish_non_exhaustive()
    }
}

impl MonitorRig {
    pub fn new(width: u32, height: u32, on_cpu: bool, accent_hex: u32) -> Self {
        let mut scene = Scene::new().environment(Environment::studio());
        let bezel_mat = Material::metal(0x1f1c17, 0.28).clearcoat(0.7);
        let trim_mat = Material::metal(accent_hex, 0.32);

        let body = scene.add(
            Node::mesh(
                Geometry::rounded_box(1.88, 1.08, 0.055, 0.024, 4),
                bezel_mat,
            )
            .at(0.0, 0.0, 0.0),
        );
        let trim = scene.add_to(
            body,
            Node::mesh(
                Geometry::rounded_box(1.805, 1.015, 0.015, 0.012, 2),
                trim_mat,
            )
            .at(0.0, 0.0, 0.022),
        );
        let screen = scene.add_to(
            body,
            Node::mesh(Geometry::plane(1.778, 1.0), Material::unlit(0xffffff)).at(0.0, 0.0, 0.031),
        );

        let rim_light = scene.add(
            Node::light(Light::point(Rgb::hex(accent_hex) * 2.2, 2.4, 8.0)).at(-1.4, 1.1, 1.6),
        );
        scene.add(Node::light(Light::sun(
            Rgb::WHITE,
            1.35,
            vec3(1.8, 2.5, 3.0),
        )));

        let mut renderer = Renderer::new(width, height).tone_mapping(ToneMapping::Linear);
        if on_cpu {
            renderer = renderer.cpu();
        }

        Self {
            scene,
            body,
            screen,
            trim,
            rim_light,
            renderer,
        }
    }

    pub fn render(
        &self,
        ui_img: &ImageData<'_>,
        pose: CameraPose,
        accent_rgb: Option<Rgb>,
    ) -> ImageData<'static> {
        let mut scene = self.scene.clone();
        scene[self.body].rotation = euler(0.0, deg(pose.body_yaw_deg), 0.0);
        if let Some(mat) = scene[self.screen].material_mut() {
            mat.map = Some(Texture::from_image(ui_img).into());
        }
        if let Some(rgb) = accent_rgb {
            if let Some(trim_mat) = scene[self.trim].material_mut() {
                trim_mat.color = rgb;
            }
            if let Some(light) = scene[self.rim_light].light_mut() {
                *light = Light::point(rgb * 2.2, 2.4, 8.0);
            }
        }
        let camera = Camera::perspective(28.0)
            .orbit(
                pose.target,
                pose.distance,
                pose.azimuth_deg,
                pose.elevation_deg,
            )
            .focus_on(pose.target, pose.focus_blur);
        self.renderer.render(&scene, &camera)
    }
}

/// Three angled metallic glass slabs arranged in an unbroken 3D arc for smooth lateral flyovers.
pub struct GalleryRig {
    scene: Scene,
    screens: [NodeId; 3],
    renderer: Renderer,
}

impl std::fmt::Debug for GalleryRig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GalleryRig").finish_non_exhaustive()
    }
}

impl GalleryRig {
    pub const PANEL_X: [f32; 3] = [-2.28, 0.0, 2.28];
    pub const PANEL_YAW_DEG: [f32; 3] = [12.0, 0.0, -12.0];
    pub const PANEL_Z: [f32; 3] = [0.22, 0.0, 0.22];

    pub fn new(width: u32, height: u32, on_cpu: bool) -> Self {
        let mut scene = Scene::new().environment(Environment::studio());
        let accents = [0xC9A44C, 0x818CF8, 0x38BDF8];
        let mut screen_ids = Vec::with_capacity(3);

        for i in 0..3 {
            let chassis = scene.add(
                Node::mesh(
                    Geometry::rounded_box(1.88, 1.08, 0.052, 0.022, 4),
                    Material::metal(0x1e1b16, 0.28).clearcoat(0.65),
                )
                .at(Self::PANEL_X[i], 0.0, Self::PANEL_Z[i]),
            );
            scene[chassis].rotation = euler(0.0, deg(Self::PANEL_YAW_DEG[i]), 0.0);
            scene.add_to(
                chassis,
                Node::mesh(
                    Geometry::rounded_box(1.805, 1.015, 0.015, 0.012, 2),
                    Material::metal(accents[i], 0.32),
                )
                .at(0.0, 0.0, 0.021),
            );
            let scr = scene.add_to(
                chassis,
                Node::mesh(Geometry::plane(1.778, 1.0), Material::unlit(0xffffff))
                    .at(0.0, 0.0, 0.030),
            );
            screen_ids.push(scr);
        }

        scene
            .add(Node::light(Light::point(Rgb::hex(0xC9A44C) * 2.0, 2.2, 10.0)).at(-2.5, 1.4, 2.2));
        scene.add(Node::light(Light::point(Rgb::hex(0x60A5FA) * 1.8, 2.0, 10.0)).at(2.5, 1.2, 2.2));
        scene.add(Node::light(Light::sun(
            Rgb::WHITE,
            1.25,
            vec3(0.0, 3.0, 4.0),
        )));

        let mut renderer = Renderer::new(width, height).tone_mapping(ToneMapping::Linear);
        if on_cpu {
            renderer = renderer.cpu();
        }

        Self {
            scene,
            screens: [screen_ids[0], screen_ids[1], screen_ids[2]],
            renderer,
        }
    }

    pub fn render(
        &self,
        images: [&ImageData<'_>; 3],
        cam_x: f32,
        cam_dist: f32,
        cam_az: f32,
        focus_z: f32,
    ) -> ImageData<'static> {
        let mut scene = self.scene.clone();
        for (idx, img) in images.iter().enumerate() {
            if let Some(mat) = scene[self.screens[idx]].material_mut() {
                mat.map = Some(Texture::from_image(img).into());
            }
        }
        let target = vec3(cam_x, -0.02, focus_z);
        let camera = Camera::perspective(28.0)
            .orbit(target, cam_dist, cam_az, 5.5)
            .focus_on(target, 5.2);
        self.renderer.render(&scene, &camera)
    }
}
