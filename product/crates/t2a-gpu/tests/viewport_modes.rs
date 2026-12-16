use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use t2a_gpu::{
    build_physics_overlay_vertices, CpuTexture, GpuContext, LightingPreset, LoadedGlbScene,
    LoadedMaterial, LoadedPrimitive, MeshVertex, OrbitCamera, ShadingMode, ViewportRenderParams,
    ViewportRenderer,
};
use t2a_types::{Box3Bounds, CharacterPhysicsIr};

fn build_procedural_texture(size: u32) -> CpuTexture {
    let mut rgba8 = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let cx = (x / 8) % 2;
            let cy = (y / 8) % 2;
            let stripe = ((x + y) / 4) % 2;
            let (r, g, b) = if (cx ^ cy) == 0 {
                (215u8, 175u8, 155u8)
            } else if stripe == 0 {
                (95u8, 130u8, 195u8)
            } else {
                (145u8, 155u8, 175u8)
            };
            rgba8.extend_from_slice(&[r, g, b, 255]);
        }
    }
    CpuTexture { width: size, height: size, rgba8 }
}

fn build_uv_sphere_scene(rings: u32, sectors: u32, radius: f32, center_y: f32) -> LoadedGlbScene {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = v * PI;
        let (sin_p, cos_p) = phi.sin_cos();
        for s in 0..=sectors {
            let u = s as f32 / sectors as f32;
            let theta = u * TAU;
            let (sin_t, cos_t) = theta.sin_cos();
            let nx = sin_p * cos_t;
            let ny = cos_p;
            let nz = sin_p * sin_t;
            let tx = -sin_t;
            let tz = cos_t;
            vertices.push(MeshVertex {
                position: [nx * radius, center_y + ny * radius, nz * radius],
                normal: [nx, ny, nz],
                tangent: [tx, 0.0, tz, 1.0],
                uv: [u, v],
                color: [1.0, 1.0, 1.0, 1.0],
            });
        }
    }
    let stride = sectors + 1;
    for r in 0..rings {
        for s in 0..sectors {
            let i0 = r * stride + s;
            let i1 = i0 + 1;
            let i2 = (r + 1) * stride + s;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i1, i2, i1, i3, i2]);
        }
    }
    let mat = LoadedMaterial {
        name: "procedural_test".to_string(),
        base_color_factor: [0.95, 0.92, 0.90, 1.0],
        metallic_factor: 0.15,
        roughness_factor: 0.42,
        base_color_tex: Some(build_procedural_texture(64)),
        ..Default::default()
    };
    LoadedGlbScene {
        primitives: vec![LoadedPrimitive { vertices, indices, material_index: 0 }],
        materials: vec![mat],
        bounds: Box3Bounds {
            min: [-radius, center_y - radius, -radius],
            max: [radius, center_y + radius, radius],
        },
    }
}

fn non_bg_pixel_count(rgba: &[u8], bg: [u8; 3]) -> usize {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .filter(|px| {
            px[0].abs_diff(bg[0]) > 6 || px[1].abs_diff(bg[1]) > 6 || px[2].abs_diff(bg[2]) > 6
        })
        .count()
}

fn diff_pixel_count(a: &[u8], b: &[u8], threshold: u8) -> usize {
    a.as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0.iter())
        .filter(|(pa, pb)| {
            pa[0].abs_diff(pb[0]) > threshold
                || pa[1].abs_diff(pb[1]) > threshold
                || pa[2].abs_diff(pb[2]) > threshold
        })
        .count()
}

fn mean_fg_rgb(rgba: &[u8], bg: [u8; 3]) -> [f64; 3] {
    let mut sum = [0.0f64; 3];
    let mut count = 0u64;
    for px in rgba.as_chunks::<4>().0 {
        if px[0].abs_diff(bg[0]) > 6 || px[1].abs_diff(bg[1]) > 6 || px[2].abs_diff(bg[2]) > 6 {
            sum[0] += px[0] as f64;
            sum[1] += px[1] as f64;
            sum[2] += px[2] as f64;
            count += 1;
        }
    }
    let denom = (count.max(1)) as f64;
    [sum[0] / denom, sum[1] / denom, sum[2] / denom]
}

#[test]
fn shading_modes_render_distinct_non_black_outputs() {
    let ctx = GpuContext::new_headless().expect("headless gpu");
    let mut renderer = ViewportRenderer::new(
        Arc::clone(&ctx.device),
        Arc::clone(&ctx.queue),
        wgpu::TextureFormat::Rgba8Unorm,
    );
    let scene = build_uv_sphere_scene(24, 32, 0.55, 1.0);
    let bounds = renderer.load_scene(&scene);
    let cam = OrbitCamera::fit_bounds(&bounds);
    let bg = [0u8, 0, 0];

    let render_mode = |vp: &mut ViewportRenderer, mode: ShadingMode| -> Vec<u8> {
        let params = ViewportRenderParams {
            shading_mode: mode,
            show_grid: false,
            clear_color: [0.0, 0.0, 0.0, 1.0],
            ..Default::default()
        };
        vp.render_offscreen_rgba8(&ctx, 224, 168, &cam, &params).expect("render mode")
    };

    let pbr = render_mode(&mut renderer, ShadingMode::PbrNeutral);
    let mtoon = render_mode(&mut renderer, ShadingMode::MToonCel);
    let pom = render_mode(&mut renderer, ShadingMode::PomHexTile);
    let normal = render_mode(&mut renderer, ShadingMode::WorldNormal);
    let clay = render_mode(&mut renderer, ShadingMode::FlatClay);

    for (name, buf) in [
        ("PbrNeutral", &pbr),
        ("MToonCel", &mtoon),
        ("PomHexTile", &pom),
        ("WorldNormal", &normal),
        ("FlatClay", &clay),
    ] {
        assert_eq!(buf.len(), 224 * 168 * 4);
        let fg = non_bg_pixel_count(buf, bg);
        assert!(fg > 2500, "{name} rendered too few non-black pixels: {fg}");
    }

    assert!(diff_pixel_count(&mtoon, &pbr, 6) > 1500, "MToonCel must differ from PbrNeutral");
    assert!(diff_pixel_count(&pom, &pbr, 4) > 1200, "PomHexTile must differ from PbrNeutral");
    assert!(diff_pixel_count(&mtoon, &pom, 6) > 1500, "MToonCel must differ from PomHexTile");
    assert!(diff_pixel_count(&normal, &clay, 6) > 1500, "WorldNormal must differ from FlatClay");
}

#[test]
fn lighting_presets_produce_measurable_color_and_luminance_differences() {
    let ctx = GpuContext::new_headless().expect("headless gpu");
    let mut renderer = ViewportRenderer::new(
        Arc::clone(&ctx.device),
        Arc::clone(&ctx.queue),
        wgpu::TextureFormat::Rgba8Unorm,
    );
    let mut scene = build_uv_sphere_scene(24, 32, 0.55, 1.0);
    scene.materials[0].base_color_tex = None;
    scene.materials[0].base_color_factor = [0.82, 0.82, 0.82, 1.0];
    let bounds = renderer.load_scene(&scene);
    let cam = OrbitCamera::fit_bounds(&bounds);
    let bg = [0u8, 0, 0];

    let mut renders = Vec::new();
    for preset in LightingPreset::ALL {
        assert!(!preset.label().is_empty());
        assert_eq!(preset.clear_color()[3], 1.0);
        let params = ViewportRenderParams {
            shading_mode: ShadingMode::PbrNeutral,
            lighting_preset: preset,
            show_grid: false,
            clear_color: [0.0, 0.0, 0.0, 1.0],
            ..Default::default()
        };
        let rgba = renderer.render_offscreen_rgba8(&ctx, 224, 168, &cam, &params).expect("preset render");
        assert!(non_bg_pixel_count(&rgba, bg) > 2500, "preset {:?} too dark", preset);
        renders.push((preset, rgba));
    }

    for i in 0..renders.len() {
        for j in (i + 1)..renders.len() {
            let diff = diff_pixel_count(&renders[i].1, &renders[j].1, 4);
            assert!(
                diff > 1000,
                "presets {:?} and {:?} too similar: only {diff} differing pixels",
                renders[i].0,
                renders[j].0
            );
        }
    }

    let studio_rgb = mean_fg_rgb(&renders[0].1, bg);
    let daylight_rgb = mean_fg_rgb(&renders[1].1, bg);
    let sunset_rgb = mean_fg_rgb(&renders[2].1, bg);
    let night_rgb = mean_fg_rgb(&renders[3].1, bg);
    let neon_rgb = mean_fg_rgb(&renders[4].1, bg);

    let sunset_warmth = sunset_rgb[0] - sunset_rgb[2];
    let night_warmth = night_rgb[0] - night_rgb[2];
    assert!(
        sunset_warmth > night_warmth + 20.0,
        "Sunset ({sunset_rgb:?}) must be warmer than Night ({night_rgb:?})"
    );
    let daylight_luma = daylight_rgb[0] + daylight_rgb[1] + daylight_rgb[2];
    let night_luma = night_rgb[0] + night_rgb[1] + night_rgb[2];
    assert!(
        daylight_luma > night_luma + 40.0,
        "Daylight ({daylight_luma}) must be brighter than Night ({night_luma})"
    );
    let neon_chroma_delta = (neon_rgb[0] - studio_rgb[0]).abs()
        + (neon_rgb[1] - studio_rgb[1]).abs()
        + (neon_rgb[2] - studio_rgb[2]).abs();
    assert!(
        neon_chroma_delta > 25.0,
        "Neon ({neon_rgb:?}) must be chromatically distinct from Studio ({studio_rgb:?})"
    );
}

#[test]
fn physics_overlay_and_live_vertex_buffer_updates_render_cleanly() {
    let physics = CharacterPhysicsIr::default_anime_humanoid();
    let overlay_verts = build_physics_overlay_vertices(&physics);
    assert!(!overlay_verts.is_empty(), "physics overlay must generate line segments");
    assert_eq!(overlay_verts.len() % 2, 0, "overlay vertices must form LineList pairs");
    for v in &overlay_verts {
        assert!(v.position.iter().all(|c| c.is_finite()), "non-finite overlay vertex: {:?}", v.position);
        assert!(v.color.iter().all(|c| c.is_finite()), "non-finite overlay color: {:?}", v.color);
    }
    let has_emerald = overlay_verts.iter().any(|v| v.color[1] > 0.8 && v.color[0] < 0.3);
    let has_cyan = overlay_verts.iter().any(|v| v.color[1] > 0.8 && v.color[2] > 0.9);
    let has_coral = overlay_verts.iter().any(|v| v.color[0] > 0.9 && v.color[1] < 0.55);
    assert!(has_emerald && has_cyan && has_coral, "expected emerald colliders, cyan springs, coral jiggle");

    let ctx = GpuContext::new_headless().expect("headless gpu");
    let mut renderer = ViewportRenderer::new(
        Arc::clone(&ctx.device),
        Arc::clone(&ctx.queue),
        wgpu::TextureFormat::Rgba8Unorm,
    );
    let mut scene = build_uv_sphere_scene(16, 24, 0.45, 1.15);
    scene.bone_world_positions.insert("head".into(), [0.0, 1.45, 0.0]);
    scene.bone_world_positions.insert("chest".into(), [0.0, 1.05, 0.0]);
    scene.bone_world_positions.insert("hips".into(), [0.0, 0.80, 0.0]);
    let bounds = renderer.load_scene(&scene);
    renderer.set_physics_overlay(Some(&physics));
    let cam = OrbitCamera::fit_bounds(&bounds);

    let base_params = ViewportRenderParams {
        shading_mode: ShadingMode::MToonCel,
        show_grid: false,
        show_physics_overlay: false,
        clear_color: [0.0, 0.0, 0.0, 1.0],
        ..Default::default()
    };
    let phys_params = ViewportRenderParams { show_physics_overlay: true, ..base_params };
    let without_phys = renderer.render_offscreen_rgba8(&ctx, 192, 192, &cam, &base_params).expect("without phys");
    let with_phys = renderer.render_offscreen_rgba8(&ctx, 192, 192, &cam, &phys_params).expect("with phys");
    let overlay_diff = diff_pixel_count(&without_phys, &with_phys, 8);
    assert!(overlay_diff > 200, "physics overlay changed too few pixels: {overlay_diff}");

    let mut deformed = scene.primitives[0].vertices.clone();
    for v in &mut deformed {
        v.position[0] += 0.28;
        v.position[1] -= 0.14;
    }
    renderer.update_primitive_vertices(0, &deformed);
    renderer.update_primitive_vertices(99, &deformed);
    let after_update = renderer.render_offscreen_rgba8(&ctx, 192, 192, &cam, &base_params).expect("after update");
    let move_diff = diff_pixel_count(&without_phys, &after_update, 8);
    assert!(move_diff > 1500, "update_primitive_vertices must mutate rendered output: {move_diff}");
}

#[test]
fn mtoon_physical_outline_grows_outside_the_surface_and_uses_material_colors() {
    let ctx = GpuContext::new_headless().unwrap();
    let mut renderer = ViewportRenderer::new(
        ctx.device.clone(), ctx.queue.clone(), wgpu::TextureFormat::Rgba8Unorm,
    );
    let mut scene = build_uv_sphere_scene(48, 64, 0.06, 0.);
    scene.materials[0].outline_color = [1., 0., 0.];
    scene.materials[0].shade_color = Some([0., 1., 0.]);
    let camera = OrbitCamera {
        target: [0.; 3], yaw: 0., pitch: 0., orthographic: true, ortho_half_height: 0.1,
        ..Default::default()
    };
    let render = |vp: &mut ViewportRenderer, width| {
        let params = ViewportRenderParams {
            shading_mode: ShadingMode::MToonCel, outline_width_mm: width,
            show_grid: false, clear_color: [0.; 4], ..Default::default()
        };
        vp.render_offscreen_rgba8(&ctx, 200, 200, &camera, &params).unwrap()
    };
    renderer.load_scene(&scene);
    let [zero, two, six, eight] = [0., 2., 6., 8.].map(|w| render(&mut renderer, w));
    let area = |frame: &[u8]| frame.as_chunks::<4>().0.iter().filter(|p| p[3] != 0).count();
    for (width, frame) in [(0., &zero), (2., &two), (6., &six), (8., &eight)] {
        let radius = (area(frame) as f32 / PI).sqrt();
        assert!((radius - (60. + width)).abs() < 0.35, "radius {radius} at {width} mm");
        for (inside, pixel) in zero.as_chunks::<4>().0.iter().zip(frame.as_chunks::<4>().0.iter()) {
            if inside[3] != 0 { assert_eq!(inside, pixel); }
        }
    }
    assert!(area(&zero) < area(&two) && area(&two) < area(&six) && area(&six) < area(&eight));
    scene.materials[0].outline_width_m = 0.006;
    renderer.load_scene(&scene);
    assert_eq!(render(&mut renderer, 2.), six);

    scene.materials[0].outline_color = [0., 0., 1.];
    renderer.load_scene(&scene);
    let blue = render(&mut renderer, 0.);
    assert_eq!(diff_pixel_count(&six, &blue, 100), area(&six) - area(&zero));
    scene.materials[0].shade_color = Some([1., 0., 0.]);
    renderer.load_scene(&scene);
    let red = render(&mut renderer, 0.);
    assert!(diff_pixel_count(&red, &blue, 25) > 1000);
    scene.materials[0].shading_toony = 0.05;
    renderer.load_scene(&scene);
    assert!(diff_pixel_count(&red, &render(&mut renderer, 0.), 10) > 1000);
}

#[test]
fn split_normals_do_not_open_the_hull_at_hard_edges() {
    let ctx = GpuContext::new_headless().unwrap();
    let mut vp = ViewportRenderer::new(ctx.device.clone(), ctx.queue.clone(), wgpu::TextureFormat::Rgba8Unorm);
    let mut scene = LoadedGlbScene::default();
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for n in [glam::Vec3::X, glam::Vec3::Y, glam::Vec3::Z, -glam::Vec3::X, -glam::Vec3::Y, -glam::Vec3::Z] {
        let i = vertices.len() as u32;
        let u = if n.x.abs() < 0.5 { glam::Vec3::X } else { glam::Vec3::Y };
        let v = n.cross(u);
        for p in [n-u-v, n+u-v, n+u+v, n-u+v] {
            vertices.push(MeshVertex {
                position: (p*0.05).to_array(), normal: n.to_array(), tangent: u.extend(1.).to_array(),
                uv: [0.; 2], color: [1.; 4],
            });
        }
        indices.extend([i, i+1, i+2, i, i+2, i+3]);
    }
    scene.primitives.push(LoadedPrimitive { vertices, indices, material_index: 0 });
    scene.materials.push(LoadedMaterial::default());
    vp.load_scene(&scene);
    let camera = OrbitCamera {
        target: [0.; 3], yaw: 0., pitch: 0., orthographic: true, ortho_half_height: 0.1,
        ..Default::default()
    };
    let params = ViewportRenderParams {
        shading_mode: ShadingMode::MToonCel, outline_width_mm: 6., show_grid: false, clear_color: [0.; 4],
        ..Default::default()
    };
    let frame = vp.render_offscreen_rgba8(&ctx, 200, 200, &camera, &params).unwrap();
    assert_eq!(frame.as_chunks::<4>().0.iter().filter(|p| p[3] != 0).count(), 106 * 106);
}
