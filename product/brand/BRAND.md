# Three2Asset Brand Identity & Visual System

## 1. Brand Essence & Positioning

- **Name**: **Three2Asset** (short CLI/mark alias: `T2A`, `three2asset`).
- **One-Sentence Promise**: Direct mathematical compilation of pure Three.js, React Three Fiber (R3F), and WebGPU/TSL code into 1:1 textured, unrigged game-engine assets (`.glb`, `.fbx`, `.usdz`) verified across 14 Khronos PBR Neutral views.
- **Visual Direction — Precision Foundry**: Anodized **Obsidian Graphite** surfaces paired with **Machined Engineering Bronze/Amber** focal accents and **Ice-Slate** code/wireframe signals. Engineered for dark-first DCC workbenches (Houdini, Substance, Blender Studio, Unreal Editor) with a high-contrast light companion system for documentation and wiki surfaces.
- **Voice**: Direct, technical, evidence-first. Lead with concrete pipeline invariants and measured metrics (`FLIP`, `IoU`, `dE00`, `SSIM`, `Normal Err`). Avoid promotional clichés, decorative eyebrow kickers above headings, and invented statistics.

## 2. Logo & App Mark Suite

The Three2Asset **Translation Prism** encodes the core compiler contract on a mathematically exact 30° orthographic isometric cube with uniform parallel channel gutters across all three internal ridges:
- **Left Facet (Ice-Slate `#7DB4D8`–`#A9D0E8`)**: Isometrically projected code-prompt chevron (`>`) representing unmodified Three.js/R3F/WebGPU source code.
- **Top Facet (Titanium Pearl `#EAF0F6` / `#CBD7E4`)**: Split equilateral triangulation facet representing `AssetIR` (`SkeletonIR` + `ClayMeshIR` dual-UV).
- **Right Facet (Machined Bronze `#F2BC6B` -> `#E5A040` -> `#B06E1D`)**: Shaded output prism representing linearly baked, JFA-dilated PBR game assets.

| File | Variant | Intended Surface |
|---|---|---|
| `assets/icon.svg` | Canonical `64×64` app icon (Obsidian squircle) | GitHub README, desktop app, favicon |
| `assets/icon.ico` | Multi-frame Windows ICO (`16, 32, 48, 64, 256`; optical `16px` master) | Windows executable & taskbar |
| `assets/icons/icon-{16..1024}.png` | Transparent PNG raster icon set (10 sizes; pixel-tuned `16px`) | Favicons, Apple touch (`180`), PWA (`192`/`512`), store (`1024`) |
| `assets/icons/icon-maskable-512.png` | Full-bleed maskable PNG (`80%` safe circle) | Android adaptive & PWA maskable icon |
| `product/brand/logo/three2asset-mark.svg` | Standalone full-color prism mark (dark ground) | Dark UI headers, splash screens |
| `product/brand/logo/three2asset-mark-light.svg` | Standalone high-contrast prism mark (light ground) | White papers, light docs, print |
| `product/brand/logo/three2asset-mark-mono-light.svg` | Single-ink `#F1F4F8` emblem | Dark monochrome watermarks & badges |
| `product/brand/logo/three2asset-mark-mono-dark.svg` | Single-ink `#11161F` emblem | Light monochrome diagrams & print |
| `product/brand/logo/three2asset-lockup-dark.svg` | Horizontal mark + outlined `Space Grotesk` wordmark (`278×64`) | Dark marketing, hero banners, dark docs (zero font dependency) |
| `product/brand/logo/three2asset-lockup-light.svg` | Horizontal mark + outlined `Space Grotesk` wordmark (`278×64`) | Light documentation, README light mode (zero font dependency) |
| `product/brand/logo/three2asset-app-icon-maskable.svg` | Vector master for adaptive maskable icons (`512×512`) | Icon generation pipeline |

### Usage & Misuse Rules
- **Minimum Size**: `16 px` for app icon/emblem (use the optically simplified `icon-16.png` frame); `120 px` width for horizontal wordmark lockups.
- **Clearspace**: Maintain at least `0.5×` mark width on all four sides.
- **Do Not**: Recolor facets to violet/purple/magenta, apply drop-shadow neon halos, skew non-uniformly, use gradient text fills on the wordmark, or revert to the retired red `"TC"` placeholder badge.

## 3. Color System (Exact OKLCH + sRGB, WCAG 2.2 Audited)

Machine-readable W3C Design Tokens live in [`product/brand/tokens.json`](tokens.json); all 50 dark, light, diagram, promo, and OKLCH pairs in [`product/brand/contrast-pairs.json`](contrast-pairs.json) pass WCAG 2.2 AA (most exceeding AAA `>= 7.0:1`). OKLCH coordinates are computed directly from sRGB hex values via exact Bjorn Ottosson OKLab/OKLCH matrices.

### Dark Workbench Palette (Primary)

| Role | Token | Hex | OKLCH | Verified Contrast |
|---|---|---|---|---|
| Void Backdrop | `bgVoid` | `#0A0D12` | `oklch(0.158 0.012 260.6)` | `17.64:1` with `inkPrimary` |
| Primary Canvas | `bgCanvas` | `#0F131A` | `oklch(0.186 0.016 261.6)` | `16.87:1` with `inkPrimary` |
| Panel Surface | `bgSurface` | `#151A23` | `oklch(0.217 0.019 262.1)` | `15.81:1` with `inkPrimary` |
| Raised Chrome | `bgElevated` | `#1C222E` | `oklch(0.252 0.024 264.0)` | `14.45:1` with `inkPrimary` |
| Hairline Border | `borderSubtle` | `#2A3344` | `oklch(0.320 0.033 262.9)` | Structural divider |
| UI Strong Border | `graphite.500` | `#64748B` | `oklch(0.554 0.041 257.4)` | `3.91:1` on `bgCanvas` (UI AA) |
| Primary Ink | `inkPrimary` | `#F1F4F8` | `oklch(0.966 0.006 255.5)` | `16.87:1` on `bgCanvas` |
| Secondary Ink | `inkSecondary` | `#B2BFCF` | `oklch(0.800 0.027 253.6)` | `9.97:1` on `bgCanvas` |
| Muted Ink | `inkMuted` | `#8292A8` | `oklch(0.655 0.038 256.4)` | `5.87:1` on `bgCanvas` |
| Primary Accent | `accentPrimary` | `#E5A040` | `oklch(0.756 0.136 71.6)` | `8.36:1` on `bgCanvas`; `8.74:1` with `#0A0D12` CTA ink |
| Signal Accent | `accentSignal` | `#7DB4D8` | `oklch(0.745 0.078 237.9)` | `8.32:1` on `bgCanvas` |
| Parity PASS | `statusPass` | `#34C782` | `oklch(0.737 0.158 157.6)` | `8.01:1` on `bgSurface` |
| Parity WARN | `statusWarn` | `#E8AA42` | `oklch(0.778 0.138 76.8)` | `8.52:1` on `bgSurface` |
| Parity FAIL | `statusFail` | `#F06464` | `oklch(0.679 0.173 22.9)` | `5.58:1` on `bgSurface` |

### Light Documentation Palette

| Role | Token | Hex | OKLCH | Verified Contrast |
|---|---|---|---|---|
| Canvas | `light.bgCanvas` | `#F7F8FA` | `oklch(0.979 0.003 264.5)` | `17.06:1` with `#11161F` |
| Card Surface | `light.bgSurface` | `#FFFFFF` | `oklch(1.000 0.000 0.0)` | `18.13:1` with `#11161F` |
| Primary Ink | `light.inkPrimary` | `#11161F` | `oklch(0.199 0.020 262.0)` | `17.06:1` on `#F7F8FA` |
| Secondary Ink | `light.inkSecondary` | `#434E61` | `oklch(0.422 0.035 261.3)` | `7.90:1` on `#F7F8FA` |
| Muted Ink | `light.inkMuted` | `#5A677D` | `oklch(0.511 0.039 260.9)` | `5.38:1` on `#F7F8FA` |
| Light Bronze Accent | `light.accentPrimary` | `#8F530C` | `oklch(0.501 0.110 62.4)` | `5.79:1` on `#F7F8FA` |
| Light Ice Accent | `light.accentSignal` | `#1E5C85` | `oklch(0.456 0.091 242.0)` | `6.76:1` on `#F7F8FA` |
| Light Status PASS | `light.statusPass` | `#136F45` | `oklch(0.480 0.106 157.4)` | `6.20:1` on `#FFFFFF` |
| Light Status FAIL | `light.statusFail` | `#B42323` | `oklch(0.501 0.181 26.8)` | `6.55:1` on `#FFFFFF` |

### Hard Palette Bans
- Zero violet, purple, indigo, or lavender in brand chrome, UI surfaces, or gradients (scientific world-normal renders and NVIDIA FLIP Magma heatmaps retain their canonical color encodings inside inspection frames only).

## 4. Typography (SIL OFL 1.1)

| Role | Font Family | Weights | License | Usage & Tracking |
|---|---|---|---|---|
| Display & Headings | `Space Grotesk` | 500, 600, 700 | `OFL-1.1` | Product wordmark (outlined in SVGs), hero headlines, panel titles (`-0.025em` to `-0.032em`, never tighter than `-0.04em`) |
| UI & Body Copy | `IBM Plex Sans` | 400, 500, 600 | `OFL-1.1` | Workbench controls, diagram prose, wiki articles (`65–75ch` measure) |
| Code & Telemetry | `JetBrains Mono` | 400, 500, 600 | `OFL-1.1` | Source code, CLI invocations, FLIP/IoU/dE00/SSIM tabular readouts (`tabular-nums`) |

## 5. Promotional Graphics Suite

All promotional artwork uses **100% real Rust-compiled 3D renders** paired with verified CC0 1.0 / Public Domain reference photographs (zero AI-synthesized 3D stand-ins, zero placeholder slots, zero cross-run-mixed metrics):

| Asset | Dimensions | Purpose & Verified Contents |
|---|---|---|
| `assets/promo/github-social-banner.png` | `1280×640` | GitHub social preview: exact Translation Prism lockup, 7-target summary (incl. R3F), `320-case + 16/16 real-world` suite averages (`FLIP 0.0035`, `IoU 1.000`, `Norm 0.33°`), and `14/14 PASS` `08-wasteland-war-interceptor` (`48.3k` tris, `FLIP 0.0037`, `Norm 0.34°`) + world-normal pass + `Apollo A7L EVA Suit` (`R3F .tsx`, `FLIP 0.0017`) |
| `assets/promo/hero-launch-visual.png` | `1920×1080` | 16:9 launch hero: left editorial + 7 engine presets incl. `React Three Fiber (.tsx)` + `01-kitbash-turret.tsx` (`512px JFA`, `14/14 PASS`) scorecard; right uncropped redesigned `2880×1800` HiDPI `t2a-studio` capture + 3 `14/14 PASS` specimen renders (`08-interceptor`, `07-galleon`, `02-apollo-astronaut-suit`) |
| `assets/promo/parity-proof-strip.png` | `1920×720` | 4-stage technical proof (`01-kitbash-turret.tsx`, `512px`, `1x SSAA`, `9` JFA passes, `14/14 PASS`): verbatim R3F source -> proto-skeleton + world normal -> real `BaseColor`, GLB-extracted `aBakeUv` wireframe, `Normal +Y` & `ORM` -> `REF/BAKED/FLIP` + 5-metric scorecard |
| `assets/promo/pipeline-architecture-diagram.svg` & `.png` | `1920×960` | Vector + raster multi-engine export diagram (`.png` rendered directly from `.svg` with local `OFL-1.1` fonts; fallback-safe across system fonts): Three.js / WebGPU+TSL / R3F -> 4-stage `AssetIR` compiler (`320-case corpus + 16/16 real-world verified`) -> 7 export bundles (`UE5`, `Unity 6`, `Godot 4`, `Roblox`, `R3F (.tsx, -cc -noq, no KTX2)`, `Web/Three.js`, `Apple USDZ`) |
| `assets/promo/category-showcase-grid.png` | `1920×1160` | Complete 4×2 8-category benchmark matrix (`1024px 2x SSAA`, all 8 categories `14/14 PASS`, zero placeholders): `Vehicles` (`08-interceptor`), `Machinery` (`13-stationary-steam-engine`), `Plants & Flora` (`06-potted-bonsai-pine`), `Environments` (`07-galleon`), `Fantasy Objects` (`02-procedural-relic`), `Humanoids` (`01-medieval-plate-knight`), `Buildings` (`09-coastal-stone-lighthouse`), `Animals` (`12-great-horned-owl`) |
| `assets/promo/real-world-photo-to-3d.png` | `1920×1080` | Side-by-side CC0 & Public Domain reference photo -> pure-math Three.js/WebGPU/R3F converted 3D asset matrix across all 8 categories (`16/16` parity PASS, `16/16` Blender `asset_audit.py` PASS, `16/16` R3F `.tsx` exported) with exact `FLIP`/`IoU`/`Norm` metrics |

## 6. Licensing & Provenance

Full per-file SHA-256 checksums, exact verified source render metrics, CC0 1.0 / Public Domain reference photograph attributions, and SPDX license identifiers are logged in [`product/brand/PROVENANCE.json`](PROVENANCE.json). Every shipped asset is original studio-authored vector geometry/compositing, derived from local Rust compiler outputs in this workspace, or paired with verified CC0 / Public Domain photographs and `OFL-1.1` fonts. Zero third-party unlicensed stock rasters or scraped assets are included.
