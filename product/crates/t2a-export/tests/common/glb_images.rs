use std::io::Cursor;

use image::codecs::png::PngEncoder;
use image::{ColorType, ImageEncoder, RgbaImage};

pub fn encode_legacy_rgba8_png(img: &RgbaImage) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    let (w, h) = img.dimensions();
    PngEncoder::new(&mut buf)
        .write_image(img.as_raw(), w, h, ColorType::Rgba8.into())
        .expect("legacy rgba8 png");
    buf.into_inner()
}

pub fn decode_glb_images(glb_bytes: &[u8]) -> Vec<Vec<u8>> {
    let glb = gltf::binary::Glb::from_slice(glb_bytes).expect("glb parse");
    let root: serde_json::Value = serde_json::from_slice(&glb.json).expect("json");
    let bin = glb.bin.as_deref().unwrap_or(&[]);
    let bvs = root["bufferViews"].as_array().expect("bufferViews");
    root["images"]
        .as_array()
        .expect("images")
        .iter()
        .map(|img| {
            let bv_idx = img["bufferView"].as_u64().unwrap() as usize;
            let bv = &bvs[bv_idx];
            let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
            let len = bv["byteLength"].as_u64().unwrap() as usize;
            assert_eq!(off % 4, 0, "image bufferView {bv_idx} not 4-byte aligned");
            bin[off..off + len].to_vec()
        })
        .collect()
}
