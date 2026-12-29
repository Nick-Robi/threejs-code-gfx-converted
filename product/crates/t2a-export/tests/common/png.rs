use std::io::Cursor;

use image::{ImageFormat, Rgba, RgbaImage};

pub fn encode_solid_png(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
    let img = RgbaImage::from_pixel(w, h, Rgba(px));
    encode_rgba_png(&img)
}

pub fn encode_rgba_png(img: &RgbaImage) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).expect("encode png");
    buf.into_inner()
}
