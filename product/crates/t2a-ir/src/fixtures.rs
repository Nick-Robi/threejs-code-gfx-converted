use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use t2a_types::{RendererMode, SourceInputKind, T2aError, T2aResult, UnbakeableTermKind};

use crate::analyzer::analyze_code_capabilities;
use crate::local_imports::collect_imported_local_files;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GoldFixtureDescriptor {
    pub id: String,
    pub title: String,
    pub file_name: String,
    pub expected_renderer_mode: RendererMode,
    pub expected_source_kind: SourceInputKind,
    pub expects_canvas_wrap: bool,
    pub expected_unbakeable_terms: Vec<UnbakeableTermKind>,
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LoadedFixture {
    pub descriptor: GoldFixtureDescriptor,
    pub file_path: PathBuf,
    pub source: String,
    pub entry_rel_path: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra_files: BTreeMap<String, String>,
}

pub fn gold_fixtures() -> Vec<GoldFixtureDescriptor> {
    vec![
        GoldFixtureDescriptor {
            id: "01-kitbash-turret".to_string(),
            title: "Kitbash Articulated Sci-Fi Turret (R3F)".to_string(),
            file_name: "01-kitbash-turret.tsx".to_string(),
            expected_renderer_mode: RendererMode::R3f,
            expected_source_kind: SourceInputKind::R3fTsx,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "R3F Canvas scene with named pivot hierarchy, Cylinder/Lathe/Extrude/Box primitives, mirrored -X wing, MeshPhysicalMaterial clearcoat, CanvasTexture markings, bumpMap, UV repeat/offset, and studio floor/lights.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "02-procedural-relic".to_string(),
            title: "Procedural Marble & Gold Relic (onBeforeCompile)".to_string(),
            file_name: "02-procedural-relic.js".to_string(),
            expected_renderer_mode: RendererMode::Webgl2,
            expected_source_kind: SourceInputKind::ThreeJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Vanilla Three.js ornate relic using MeshStandardMaterial + onBeforeCompile 3D procedural marble/gold veins, roughness variation, HDR emissive runes, and vertex displacement.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "03-tsl-webgpu-crystal".to_string(),
            title: "WebGPU + TSL Procedural Crystal Cluster".to_string(),
            file_name: "03-tsl-webgpu-crystal.js".to_string(),
            expected_renderer_mode: RendererMode::WebgpuTsl,
            expected_source_kind: SourceInputKind::WebgpuTslJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "WebGPU + TSL MeshPhysicalNodeMaterial with procedural colorNode, roughnessNode, metalnessNode, emissiveNode, and positionNode vertex displacement.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "04-shader-stylized-orb".to_string(),
            title: "Custom ShaderMaterial Stylized Arcane Orb".to_string(),
            file_name: "04-shader-stylized-orb.js".to_string(),
            expected_renderer_mode: RendererMode::Webgl2,
            expected_source_kind: SourceInputKind::ThreeJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: vec![
                UnbakeableTermKind::ViewDependent,
                UnbakeableTermKind::TimeVarying,
                UnbakeableTermKind::CustomShaderUnlit,
            ],
            description: "Custom THREE.ShaderMaterial with world-space banding, triplanar pattern, cameraPosition Fresnel rim, and uTime uniform testing KHR_materials_unlit bake and unbakeable diagnostics.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "05-instanced-flora".to_string(),
            title: "Instanced Botanical Cluster with Cutout Foliage".to_string(),
            file_name: "05-instanced-flora.js".to_string(),
            expected_renderer_mode: RendererMode::Webgl2,
            expected_source_kind: SourceInputKind::ThreeJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "THREE.InstancedMesh with instanceColor, TubeGeometry CatmullRomCurve3 stems for analytical SkeletonIR extraction, and alphaTest cutout leaf blades.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "06-bare-r3f-lantern".to_string(),
            title: "Bare R3F Transmissive Lantern Component".to_string(),
            file_name: "06-bare-r3f-lantern.tsx".to_string(),
            expected_renderer_mode: RendererMode::R3f,
            expected_source_kind: SourceInputKind::R3fTsx,
            expects_canvas_wrap: true,
            expected_unbakeable_terms: Vec::new(),
            description: "Bare default-exported R3F Lantern component without Canvas wrapper, featuring intersecting frame primitives, MeshPhysicalMaterial transmission, and an HDR emissive filament core.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "07-abyssal-sunken-galleon".to_string(),
            title: "Abyssal Sunken Galleon & Manta Ray (WebGPU/TSL)".to_string(),
            file_name: "07-abyssal-sunken-galleon.js".to_string(),
            expected_renderer_mode: RendererMode::WebgpuTsl,
            expected_source_kind: SourceInputKind::WebgpuTslJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "High-poly pure-code WebGPU + TSL sunken wooden galleon with 16 curved plank strakes per side, starboard hull breach exposing internal oak ribs, stern gallery windows, swaying hanging brass lantern, leaning foremast with tattered sails and catenary rigging, 6 cast-bronze broadside cannons, coral/sponge clusters, swaying kelp stalks, and a sculpted gliding manta ray.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "08-wasteland-war-interceptor".to_string(),
            title: "Wasteland War-Interceptor Buggy (WebGPU/TSL + InstancedMesh)".to_string(),
            file_name: "08-wasteland-war-interceptor.js".to_string(),
            expected_renderer_mode: RendererMode::WebgpuTsl,
            expected_source_kind: SourceInputKind::WebgpuTslJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "High-poly pure-code WebGPU + TSL desert war-buggy with welded tubular steel roll-cage, louvered desert-armored body shell, spiked V-bull-bar, articulated double-wishbone suspension with helical coilover springs and slotted brakes, 4 deep-dish beadlock wheels with InstancedMesh mud-terrain tread lugs, exposed supercharged V8 blower with 8 heat-blued exhaust headers and side-pipes, twin cobalt nitro canisters, roof halogen spotlights, and LED brake bar.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "09-celestial-armillary-chronometer".to_string(),
            title: "Grand Celestial Armillary & Tourbillon Chronometer (WebGPU/TSL)".to_string(),
            file_name: "09-celestial-armillary-chronometer.js".to_string(),
            expected_renderer_mode: RendererMode::WebgpuTsl,
            expected_source_kind: SourceInputKind::WebgpuTslJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Ultra-HD WebGPU + TSL horological armillary chronometer with 2048px guilloche & engraved degree normal maps, Nero Marquina veined marble, 8-gear involute tourbillon vault, drawRange sterling Vernier arc, pinned star-studs, and displaced Helios sun.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "10-karakuri-shogun-mecha-shrine".to_string(),
            title: "Karakuri Shogun Mecha & Torii Docking Shrine (R3F + Drei)".to_string(),
            file_name: "10-karakuri-shogun-mecha-shrine.tsx".to_string(),
            expected_renderer_mode: RendererMode::R3f,
            expected_source_kind: SourceInputKind::R3fTsx,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Ultra-HD R3F + Drei Karakuri Shogun Mecha in a vermilion Torii shrine with 2048px woven silk odoshi, Damascus odachi blades, chased gilded brass & maki-e relief normal maps, transmissive quartz reactor, and tethered calibration drone.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "11-abyssal-elder-wyrm-bust".to_string(),
            title: "Abyssal Elder Wyrm & Geode Bust (WebGPU/TSL)".to_string(),
            file_name: "11-abyssal-elder-wyrm-bust.js".to_string(),
            expected_renderer_mode: RendererMode::WebgpuTsl,
            expected_source_kind: SourceInputKind::WebgpuTslJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Ultra-HD WebGPU + TSL organic dragon bust with sculpted cranium/mandible, 450+ overlapping keeled dermal scales, annulated keratin horns, striated fangs, wet mucosa gums, transmissive fin webbing, and aquamarine geode plinth.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "12-gothic-cathedral-rose-reliquary".to_string(),
            title: "Gothic Rose-Window Cathedral Reliquary (R3F + Drei)".to_string(),
            file_name: "12-gothic-cathedral-rose-reliquary.tsx".to_string(),
            expected_renderer_mode: RendererMode::R3f,
            expected_source_kind: SourceInputKind::R3fTsx,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Ultra-HD R3F architectural reliquary with 2048px chiselled ashlar limestone, 16-petal pierced stone rose window, leaded stained-glass relief normals, flying buttresses, overlapping verdigris copper spires, and gilded crockets.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "13-radial-aviation-engine-cutaway".to_string(),
            title: "9-Cylinder Radial Aviation Engine & Propeller (WebGPU/TSL)".to_string(),
            file_name: "13-radial-aviation-engine-cutaway.js".to_string(),
            expected_renderer_mode: RendererMode::WebgpuTsl,
            expected_source_kind: SourceInputKind::WebgpuTslJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Ultra-HD WebGPU + TSL 9-cylinder radial aero engine on chromoly test stand with 198 machined cooling fins, CNC toolpath crankcase normals, 18 chrome pushrods, braided hoses, knurled AN brass fittings, heat-tinted collector ring, and 3-blade prop.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "14-ancient-juniper-bonsai-terrarium".to_string(),
            title: "Ancient Deadwood Juniper Bonsai & Lantern Terrarium (R3F)".to_string(),
            file_name: "14-ancient-juniper-bonsai-terrarium.tsx".to_string(),
            expected_renderer_mode: RendererMode::R3f,
            expected_source_kind: SourceInputKind::R3fTsx,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Ultra-HD R3F botanical ecosystem in a 2048px crackle-glazed celadon raku pot with twisted moyogi peeling juniper bark, bleached shari deadwood spiral, 392 instanced needle clusters, velvet moss, akadama granules, and granite yukimi lantern.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "15-artisan-bespoke-chronograph-sneaker".to_string(),
            title: "Artisan Full-Grain Leather & Ripstop High-Top Sneaker (R3F)".to_string(),
            file_name: "15-artisan-bespoke-chronograph-sneaker.tsx".to_string(),
            expected_renderer_mode: RendererMode::R3f,
            expected_source_kind: SourceInputKind::R3fTsx,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Ultra-HD R3F bespoke footwear with 2048px full-grain pebbled calfskin & ballistic ripstop normal maps, 188 individual 3D saddle-stitch thread loops, 16 hex eyelets, herringbone laces, visible air-sole window, and micro-siped gum lugs.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "16-baroque-damascus-flintlock-pistol".to_string(),
            title: "Baroque Damascus Flintlock Duelling Pistol (WebGPU/TSL)".to_string(),
            file_name: "16-baroque-damascus-flintlock-pistol.js".to_string(),
            expected_renderer_mode: RendererMode::WebgpuTsl,
            expected_source_kind: SourceInputKind::WebgpuTslJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Ultra-HD WebGPU + TSL 18th-century duelling pistol on velvet cradle with 2048px twist-Damascus octagonal barrel, acid-etched Baroque acanthus lockplate, diamond-checkered burl walnut grip, ormolu gilded mounts, and translucent agate flint.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "17-artisanal-espresso-grouphead-station".to_string(),
            title: "Artisanal Lever Espresso Grouphead & Hammered Copper Boiler (R3F)".to_string(),
            file_name: "17-artisanal-espresso-grouphead-station.tsx".to_string(),
            expected_renderer_mode: RendererMode::R3f,
            expected_source_kind: SourceInputKind::R3fTsx,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Ultra-HD R3F lever espresso station with 2048px tsuchime hammered copper boiler, rotary-brushed 316L E61 grouphead, engraved BAR manometer under borosilicate glass, bottomless walnut portafilter, and crackle stoneware cup with crema.".to_string(),
        },
        GoldFixtureDescriptor {
            id: "18-cassini-deep-space-probe-bus".to_string(),
            title: "Cassini-Class Deep-Space Probe & Gold Kapton MLI Bus (WebGPU/TSL)".to_string(),
            file_name: "18-cassini-deep-space-probe-bus.js".to_string(),
            expected_renderer_mode: RendererMode::WebgpuTsl,
            expected_source_kind: SourceInputKind::WebgpuTslJs,
            expects_canvas_wrap: false,
            expected_unbakeable_terms: Vec::new(),
            description: "Ultra-HD WebGPU + TSL deep-space spacecraft with 3D-sculpted & 2048px crinkled gold/silver Kapton MLI thermal blankets, 2.2m ribbed parabolic dish, finned graphite RTGs, 14-bay magnetometer truss boom, sapphire optics, and GaAs solar wing.".to_string(),
        },
    ]
}

fn find_fixtures_upward(start: &Path) -> Option<PathBuf> {
    let mut cur = Some(start);
    while let Some(dir) = cur {
        let cand = dir.join("product").join("fixtures");
        if cand.is_dir() {
            return Some(cand);
        }
        let direct = dir.join("fixtures");
        if direct.is_dir() && direct.join("01-kitbash-turret.tsx").is_file() {
            return Some(direct);
        }
        cur = dir.parent();
    }
    None
}

pub fn resolve_fixtures_dir() -> T2aResult<PathBuf> {
    if let Ok(env_dir) = std::env::var("THREE2ASSET_FIXTURES_DIR") {
        let p = PathBuf::from(env_dir);
        if p.is_dir() {
            return Ok(p);
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        if let Some(found) = find_fixtures_upward(&cwd) {
            return Ok(found);
        }
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(found) = find_fixtures_upward(manifest_dir) {
        return Ok(found);
    }
    Err(T2aError::NotFound(
        "could not locate product/fixtures directory".to_string(),
    ))
}

pub fn get_gold_fixture(id: &str) -> T2aResult<GoldFixtureDescriptor> {
    gold_fixtures()
        .into_iter()
        .find(|f| f.id == id)
        .ok_or_else(|| T2aError::NotFound(format!("unknown gold fixture id: {id}")))
}

pub fn load_gold_fixture_source(id: &str) -> T2aResult<LoadedFixture> {
    let dir = resolve_fixtures_dir()?;
    load_fixture_by_id(id, &dir)
}

fn title_from_id(id: &str) -> String {
    id.split(['-', '_'])
        .filter(|s| !s.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn is_fixture_source_ext(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(),
        Some("js" | "mjs" | "jsx" | "ts" | "mts" | "tsx")
    )
}

pub fn load_fixture_by_id(id: &str, fixtures_dir: &Path) -> T2aResult<LoadedFixture> {
    if let Ok(descriptor) = get_gold_fixture(id) {
        let file_path = fixtures_dir.join(&descriptor.file_name);
        let source = fs::read_to_string(&file_path)?;
        let (entry_rel_path, extra_files) = collect_imported_local_files(&file_path, &source);
        return Ok(LoadedFixture {
            descriptor,
            file_path,
            source,
            entry_rel_path,
            extra_files,
        });
    }
    for entry in fs::read_dir(fixtures_dir)? {
        let path = entry?.path();
        if !path.is_file() || !is_fixture_source_ext(&path) {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem == id {
            let file_name = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(id)
                .to_string();
            let source = fs::read_to_string(&path)?;
            let (entry_rel_path, extra_files) = collect_imported_local_files(&path, &source);
            let mut analysis = analyze_code_capabilities(&source, &file_name)?;
            for (extra_rel, extra_src) in &extra_files {
                if let Ok(extra_an) = analyze_code_capabilities(extra_src, extra_rel) {
                    if extra_an.features.has_web_gpu_tsl {
                        analysis.features.has_web_gpu_tsl = true;
                        analysis.renderer_mode = RendererMode::WebgpuTsl;
                    }
                }
            }
            let descriptor = GoldFixtureDescriptor {
                id: stem.to_string(),
                title: title_from_id(stem),
                file_name,
                expected_renderer_mode: analysis.renderer_mode,
                expected_source_kind: analysis.source_kind,
                expects_canvas_wrap: analysis.needs_canvas_wrap,
                expected_unbakeable_terms: analysis.unbakeable_terms,
                description: format!("Dynamic fixture loaded from {}", path.display()),
            };
            return Ok(LoadedFixture {
                descriptor,
                file_path: path,
                source,
                entry_rel_path,
                extra_files,
            });
        }
    }
    Err(T2aError::NotFound(format!("fixture not found: {id}")))
}

pub fn discover_fixtures_in(fixtures_dir: &Path) -> T2aResult<Vec<LoadedFixture>> {
    let mut loaded = Vec::new();
    let mut seen = BTreeSet::new();

    for desc in gold_fixtures() {
        let file_path = fixtures_dir.join(&desc.file_name);
        if file_path.is_file() {
            let source = fs::read_to_string(&file_path)?;
            let (entry_rel_path, extra_files) = collect_imported_local_files(&file_path, &source);
            seen.insert(desc.id.clone());
            loaded.push(LoadedFixture {
                descriptor: desc,
                file_path,
                source,
                entry_rel_path,
                extra_files,
            });
        }
    }

    let mut extra_paths = Vec::new();
    for entry in fs::read_dir(fixtures_dir)? {
        let path = entry?.path();
        if path.is_file() && is_fixture_source_ext(&path) {
            extra_paths.push(path);
        }
    }
    extra_paths.sort();

    for path in extra_paths {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if stem.is_empty() || seen.contains(stem) {
            continue;
        }
        seen.insert(stem.to_string());
        if let Ok(item) = load_fixture_by_id(stem, fixtures_dir) {
            loaded.push(item);
        }
    }

    Ok(loaded)
}
