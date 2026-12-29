use std::borrow::Cow;

use gltf::binary::{Glb, Header};
use serde_json::Value;

pub fn patch_glb_json(bytes: &[u8], patch: impl FnOnce(&mut Value)) -> Vec<u8> {
    let glb = Glb::from_slice(bytes).expect("glb parse");
    let mut root: Value = serde_json::from_slice(&glb.json).expect("glb json");
    patch(&mut root);
    Glb {
        header: Header { magic: *b"glTF", version: 2, length: 0 },
        json: Cow::Owned(serde_json::to_vec(&root).expect("json encode")),
        bin: glb.bin,
    }
    .to_vec()
    .expect("glb rebuild")
}
