use t2a_gpu::{
    load_glb_bytes, GpuContext, LoadedGlbScene, LoadedMaterial, LoadedPrimitive, MeshVertex,
    OrbitCamera, ShadingMode, ViewportRenderParams, ViewportRenderer,
};
use t2a_types::MaterialAlphaMode;
use wgpu::TextureFormat;

#[test]
fn generated_normals_follow_world_winding() {
    for (scale, supplied) in [(1, false), (-1, true), (-1, false)] {
        let normal = if supplied { r#","NORMAL":1"# } else { "" };
        let json = format!(
            r#"{{
            "asset":{{"version":"2.0"}}, "nodes":[{{"mesh":0,"scale":[{scale},1,1]}}],
            "meshes":[{{"primitives":[{{"attributes":{{"POSITION":0{normal}}}}}]}}],
            "buffers":[{{"byteLength":72}}],"bufferViews":[{{"buffer":0,"byteLength":72}}],
            "accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},
                {{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","byteOffset":36}}]
        }}"#
        );
        let data: [f32; 18] = [
            0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 0., 1., 0., 0., 1., 0., 0., 1.,
        ];
        let glb = gltf::binary::Glb {
            header: gltf::binary::Header {
                magic: *b"glTF",
                version: 2,
                length: 0,
            },
            json: json.as_bytes().into(),
            bin: Some(bytemuck::cast_slice(&data).into()),
        }
        .to_vec()
        .unwrap();
        let scene = load_glb_bytes(&glb).unwrap();
        let p = &scene.primitives[0];
        assert_eq!(p.indices, if scale < 0 { [0, 2, 1] } else { [0, 1, 2] });
        for v in &p.vertices {
            assert_eq!(v.normal, [0., 0., 1.], "scale={scale}, supplied={supplied}");
        }
    }
}

fn triangle(material_index: usize, z: f32) -> LoadedPrimitive {
    let vertices = [[-1., -1., z], [1., -1., z], [0., 1., z]]
        .map(|position| MeshVertex {
            position,
            normal: [0., 0., 1.],
            tangent: [1., 0., 0., 1.],
            uv: [0.; 2],
            color: [1.; 4],
        })
        .to_vec();
    LoadedPrimitive {
        vertices,
        indices: vec![0, 1, 2],
        material_index,
    }
}

fn material(r: f32, b: f32) -> LoadedMaterial {
    LoadedMaterial {
        base_color_factor: [r, 0., b, 0.5],
        unlit: true,
        alpha_mode: MaterialAlphaMode::Blend,
        double_sided: true,
        ..Default::default()
    }
}

fn renderer(ctx: &GpuContext, format: TextureFormat) -> ViewportRenderer {
    ViewportRenderer::new(ctx.device.clone(), ctx.queue.clone(), format)
}

fn center(
    ctx: &GpuContext,
    view: &mut ViewportRenderer,
    yaw: f32,
    shading_mode: ShadingMode,
) -> [u8; 4] {
    let camera = OrbitCamera {
        target: [0.; 3],
        yaw,
        pitch: 0.,
        ..Default::default()
    };
    let params = ViewportRenderParams {
        shading_mode,
        show_grid: false,
        rim_strength: 0.,
        clear_color: [0.; 4],
        ..Default::default()
    };
    let frame = view
        .render_offscreen_rgba8(ctx, 17, 17, &camera, &params)
        .unwrap();
    frame.as_chunks::<4>().0[17 * 8 + 8]
}

#[test]
fn readback_is_rgba_even_on_bgra_surfaces() {
    let ctx = GpuContext::new_headless().unwrap();
    for format in [
        TextureFormat::Rgba8Unorm,
        TextureFormat::Rgba8UnormSrgb,
        TextureFormat::Bgra8Unorm,
        TextureFormat::Bgra8UnormSrgb,
    ] {
        let mut view = renderer(&ctx, format);
        let params = ViewportRenderParams {
            show_grid: false,
            clear_color: [1., 0., 0., 1.],
            ..Default::default()
        };
        let pixels = view
            .render_offscreen_rgba8(&ctx, 17, 2, &OrbitCamera::default(), &params)
            .unwrap();
        assert_eq!(pixels, [255, 0, 0, 255].repeat(34), "{format:?}");
    }
    let mut view = renderer(&ctx, TextureFormat::Rgb10a2Unorm);
    assert!(view
        .render_offscreen_rgba8(
            &ctx,
            17,
            2,
            &OrbitCamera::default(),
            &ViewportRenderParams::default()
        )
        .is_err());
}

#[test]
fn manual_scene_uses_default_material() {
    let ctx = GpuContext::new_headless().unwrap();
    let mut view = renderer(&ctx, TextureFormat::Rgba8Unorm);
    let mut scene = LoadedGlbScene {
        primitives: vec![triangle(42, 0.)],
        materials: vec![LoadedMaterial::default()],
        ..Default::default()
    };
    view.load_scene(&scene);
    let expected = center(&ctx, &mut view, 0., ShadingMode::PbrNeutral);
    assert_eq!(expected[3], 255);
    scene.materials.clear();
    view.load_scene(&scene);
    assert_eq!(
        center(&ctx, &mut view, 0., ShadingMode::PbrNeutral),
        expected
    );
}

#[test]
fn blended_back_face_obeys_material_sidedness() {
    let ctx = GpuContext::new_headless().unwrap();
    let mut view = renderer(&ctx, TextureFormat::Rgba8Unorm);
    let mut scene = LoadedGlbScene {
        primitives: vec![triangle(0, 0.)],
        materials: vec![material(1., 0.)],
        ..Default::default()
    };
    scene.primitives[0].indices.swap(1, 2);
    view.load_scene(&scene);
    assert!(center(&ctx, &mut view, 0., ShadingMode::PbrNeutral)[0] > 80);
    scene.materials[0].double_sided = false;
    view.load_scene(&scene);
    assert_eq!(center(&ctx, &mut view, 0., ShadingMode::PbrNeutral), [0; 4]);
}

#[test]
fn blended_layers_follow_view_and_pose() {
    let ctx = GpuContext::new_headless().unwrap();
    let mut view = renderer(&ctx, TextureFormat::Rgba8Unorm);
    let mut scene = LoadedGlbScene {
        primitives: vec![triangle(0, 0.3), triangle(1, -0.3)],
        materials: vec![material(1., 0.), material(0., 1.)],
        ..Default::default()
    };
    view.load_scene(&scene);
    let front = center(&ctx, &mut view, 0., ShadingMode::PbrNeutral);
    assert!(front[0] > front[2] && front[2] > 30, "{front:?}");
    let back = center(
        &ctx,
        &mut view,
        std::f32::consts::PI,
        ShadingMode::PbrNeutral,
    );
    assert!(back[2] > back[0] && back[0] > 30, "{back:?}");
    scene.primitives.reverse();
    view.load_scene(&scene);
    assert_eq!(center(&ctx, &mut view, 0., ShadingMode::PbrNeutral), front);
    view.update_primitive_vertices(0, &triangle(1, 0.6).vertices);
    assert_eq!(center(&ctx, &mut view, 0., ShadingMode::PbrNeutral), back);
}

#[test]
fn mtoon_shade_is_independent_of_base_factor() {
    let ctx = GpuContext::new_headless().unwrap();
    let mut view = renderer(&ctx, TextureFormat::Rgba8Unorm);
    let mut scene = LoadedGlbScene {
        primitives: vec![triangle(0, 0.)],
        materials: vec![LoadedMaterial {
            shade_color: Some([0., 0., 1.]),
            shading_shift: -1.,
            ..Default::default()
        }],
        ..Default::default()
    };
    for blue in [1., 0., 0.0001] {
        scene.materials[0].base_color_factor = [1., 0., blue, 1.];
        view.load_scene(&scene);
        let pixel = center(&ctx, &mut view, 0., ShadingMode::MToonCel);
        assert!(pixel[2] > 120 && pixel[0] < 50, "{blue}: {pixel:?}");
    }
}
