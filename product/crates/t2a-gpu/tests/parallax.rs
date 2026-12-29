use t2a_gpu::{
    CpuTexture, GpuContext, LoadedGlbScene, LoadedMaterial, LoadedPrimitive, MeshVertex,
    OrbitCamera, ShadingMode, ViewportRenderParams, ViewportRenderer,
};

fn texture(f: impl Fn(f32) -> [u8; 4]) -> CpuTexture {
    let rgba8 = (0..1024).flat_map(|i| f((i as f32 + 0.5) / 1024.)).collect();
    CpuTexture { width: 1024, height: 1, rgba8 }
}

fn relief_plane() -> LoadedGlbScene {
    let vertices = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[x,y]| MeshVertex {
        position: [x,y,0.], normal: [0.,0.,1.], tangent: [1.,0.,0.,1.],
        uv: [x * 0.25, y * 0.25], color: [1.; 4],
    });
    let material = LoadedMaterial {
        unlit: true, base_color_factor: [1.; 4],
        base_color_tex: Some(texture(|u| {
            if (0.018..0.022).contains(&u) { [255,0,0,255] }
            else if (0.034..0.042).contains(&u) { [0,255,0,255] }
            else { [0,0,255,255] }
        })),
        ..Default::default()
    };
    LoadedGlbScene {
        primitives: vec![LoadedPrimitive { vertices: vertices.into(), indices: vec![0,1,2,0,2,3], material_index: 0 }],
        materials: vec![material], ..Default::default()
    }
}

#[test]
fn grazing_ray_hits_the_first_ao_wall_and_normal_incidence_has_no_offset() {
    let ctx = GpuContext::new_headless().unwrap();
    let mut vp = ViewportRenderer::new(ctx.device.clone(), ctx.queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
    let mut scene = relief_plane();
    let render = |vp: &mut ViewportRenderer, yaw| {
        let params = ViewportRenderParams {
            shading_mode: ShadingMode::PomHexTile, show_grid: false, ..Default::default()
        };
        let camera = OrbitCamera {
            pitch: 0., yaw, target: [0.; 3], orthographic: true, ortho_half_height: 0.4, ..Default::default()
        };
        vp.render_offscreen_rgba8(&ctx, 129, 129, &camera, &params).unwrap()
    };
    let center = |image: &[u8]| {
        let i = 4 * (129 * 64 + 64);
        [image[i], image[i+1], image[i+2]]
    };
    let grazing = -0.9;
    vp.load_scene(&scene);
    let flat = render(&mut vp, grazing);
    let normal = render(&mut vp, 0.);
    scene.materials[0].orm_tex = Some(texture(|_| [0,255,0,255]));
    vp.load_scene(&scene);
    let deep = render(&mut vp, grazing);
    assert_eq!(render(&mut vp, 0.), normal);
    assert!(center(&flat)[2] > 200);
    assert!(center(&deep)[1] > 200, "deep floor {:?}", center(&deep));
    scene.materials[0].orm_tex = Some(texture(|u| [if !(0.020..=0.9).contains(&u) { 0 } else { 255 },255,0,255]));
    vp.load_scene(&scene);
    let wall = render(&mut vp, grazing);
    assert_eq!(render(&mut vp, 0.), normal);
    assert!(center(&wall)[0] > 200, "first wall {:?}", center(&wall));
    scene.materials[0].orm_tex = None;
    scene.materials[0].normal_tex = Some(texture(|_| [255,128,128,255]));
    vp.load_scene(&scene);
    assert_eq!(render(&mut vp, 0.), normal);
    assert!(center(&render(&mut vp, grazing))[0] > 200);
}

#[test]
fn a_raised_wall_between_the_hit_and_key_light_casts_a_shadow() {
    let ctx = GpuContext::new_headless().unwrap();
    let mut vp = ViewportRenderer::new(ctx.device.clone(), ctx.queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
    let mut scene = relief_plane();
    let camera = OrbitCamera {
        pitch: 0., yaw: 0., target: [0.; 3], orthographic: true, ortho_half_height: 0.4,
        ..Default::default()
    };
    let params = ViewportRenderParams {
        shading_mode: ShadingMode::PomHexTile, show_grid: false, ..Default::default()
    };
    let mut sample = |wall| {
        scene.materials[0] = LoadedMaterial {
            base_color_factor: [0.5, 0.5, 0.5, 1.], occlusion_strength: 0.,
            orm_tex: Some(texture(|u| {
                let occlusion = if wall && (0.005..0.2).contains(&u) { 255 } else { 0 };
                [occlusion, 255, 0, 255]
            })),
            ..Default::default()
        };
        vp.load_scene(&scene);
        let frame = vp.render_offscreen_rgba8(&ctx, 129, 129, &camera, &params).unwrap();
        frame[4 * (129 * 64 + 64)]
    };
    let (open, shadow) = (sample(false), sample(true));
    assert!(open.saturating_sub(shadow) > 15, "open {open}, occluded {shadow}");
}
