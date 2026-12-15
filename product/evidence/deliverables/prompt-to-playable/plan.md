# Prompt to playable assets

## 1. Goal and status

As an artist I want to describe an original character, fitted prop, vehicle or place, inspect an editable code concept, refine a detailed self-contained Three.js model, then translate it into component meshes with UVs, materials, pivots and usable deformation in Unity or Unreal. Treat high-end contemporary games as visual quality references. No borrowed game assets. Measure concept quality separately from translation. A perfect copy of a primitive is still a primitive.

At 3187ff6 the repository check passes, 14 sandbox extraction checks pass, Studio has 32 pending prior UI files (18 previous tests), no baseline JSON, and the local ignored recovered scratch directory has 19 lint findings. The historical done contract scores 0, describes v1 unrigged assets and needs owner sign-off. Preserve that history. New work is a v2 extension. Use original designs. The Afterlight article (https://developers.openai.com/blog/building-afterlight-with-astra) describes iterative code, lighting and reference review. Static mesh export alone cannot reproduce a custom real-time renderer.

Acceptance conditions

1. A local text description produces editable concept.js and model.js sharing a validated design, with visibly different draft and detail levels. An explicit AI path accepts custom designs beyond the starter vocabulary. No network by default, silent fallbacks, dynamic evaluation on the host or credentials in files. Reproducible saved outputs. Reject unsupported or malformed input.
2. Studio opens the prompt, renders a real draft, retains unsaved work on cancel, moves the chosen source to its editor and uses Translate & Bake. CLI creates the same files and supports headless replay.
3. Compare different proportions, features, palette and fitted components. A common connected rest skeleton has limb chains, shaped hands and head. Surface loops, nondegenerate UVs and PBR details. Check blended knees/elbows and rigid attachments. Four separate wheels and named environment modules remain transformable after import.
4. Require complete, finite normalized joint streams and correct rebinding at rest and after changes of pose. Reject invalid bones or silent stripping. Require real visible coverage in each of fourteen views and disclose individual failures. No success by averages alone.
5. Load in Unity 6, validate character rig, bend and restore a limb, inspect materials, topology and UVs, move a wheel independently and test walkable collision. Verify UE5 bundle independently, distinguish its FBX reimport from actual Unreal editor checks. Render and review. No universal quality, engine, facial animation, or release claim without evidence.

## 2. Read first

Read GEMINI.md, AGENTS.md, tools/rehab/DEFECTS.md, .agents/rules/code-comments.md, PRODUCTION.md lines 12–45, studio/ROSTER.md and .rehab-lint.json. Use pstack design, gamedev-pipeline-router, blender-character-rigging, blender-asset-qa. Root profiles describe earlier package names. For this native branch use the exact task write globs below with matching Rust or JS responsibilities. Do not change profiles or protected files. Parent coordinator owns this plan and final evidence.

Golden paths from 3187ff6

- product/fixtures/corpus/lib/geom_kit.js:215 skin attributes, product/fixtures/detail/micro_textures.ts:44 procedural surfaces, product/fixtures/corpus/lib/builders_humanoids.js:90 independent chains to replace for new work.
- product/crates/t2a-ir/src/lib.rs:1 public modules, t2a-runtime/src/pipeline.rs:83 live capture, t2a-cli/src/commands.rs:20 conversion, t2a-studio/src/state_actions.rs:142 source state and t2a-studio/tests/workbench_interactions.rs:1 offscreen interactions in the UI prerequisite.
- product/sandbox-js/src/scene_primitives.mjs:53 poses, bridge.mjs:231 serialization, t2a-types/src/transfer.rs:88 attributes, t2a-geom/src/conditioner.rs:138 remaps, t2a-export/src/glb_writer.rs:73 inverse binds, glb_merge.rs:94 consolidation and t2a-runtime/src/pipeline_export.rs:46 entry. Use t2a-export/tests/skin_and_r3f.rs:39 fixtures.
- t2a-qa/src/runner.rs:1 captures and gates.rs:94 pass criteria. product/workers/blender/convert_engines.py:125 FBX exports. Preserve UV channels, tangent winding, scale, skeleton parents, armature and target flags. Never change unrelated packages, engine sidecars, GUIDs, public imports or fixtures.

## 3. Work lanes and interfaces

Paths below prefixed t2a- are under product/crates/. All tests named below are new, or new cases inside owned modules. No edits to existing test files. One independent writer per row. Worktree F and main feature checkout A can proceed concurrently. Each fresh lead owns only their section of proof and path-scoped commits, delegates to workers. Source tasks must not write Git. Keep files under 400 lines. Agent API bounds apply even to prompts copied from untrusted sources.

### F. Independent translation checkpoint, isolated checkout

F1 geometry_skeleton_engineer owns product/sandbox-js/src/{scene_primitives,scene_extract,bridge}.mjs, product/assets/sandbox/runtime.min.js rebuilt by node product/sandbox-js/build.mjs, product/sandbox-js/tests/skin_binding.test.mjs, t2a-geom/src/{conditioner,lib,skin_binding}.rs, t2a-export/src/{glb_writer,skin_binding,lib}.rs, t2a-export/tests/skin_binding.rs and .rehab/defects/skin-binding.json. Serialize this entire path. Preserve weighed rest geometry and authored inverse binds in canonical space across mesh/pivot transforms, while retaining the captured pose. Guard incomplete streams, missing bone mappings and destructive remesh. Inspect any generated drift before staging. Proof per scene_primitives:53 and glb_writer:73 with non-neutral posed fixture. Mutate by deleting a bone mapping or recomputing a posed inverse. Require failure on return to rest.
F2 engine_export_engineer owns t2a-runtime/src/pipeline_export.rs, t2a-export/src/{glb_merge,glb_merge_ops}.rs, t2a-export/tests/moving_parts.rs, .rehab/defects/moving-parts.json. Preserve subtrees rooted at authored nodes named T2A_Part_* through static merging and pruning, including nested children. No change to unmarked static draw call optimization. Mutate by stripping the boundary and require the equal-material wheels check to fail. Exemplar glb_merge:94.
F3 qa_lead reviews, verification engineer writes t2a-qa/src/{runner,gates,metrics}.rs, t2a-qa/tests/view_integrity.rs and .rehab/defects/view-integrity.json. Reject missing, empty or nonfinite comparisons and individual bad views with camera IDs. Preserve good inputs and existing threshold definitions. Mutate by blanking a single pair or corrupting one previously hidden view. Exemplar runner:1.
F4 security_ci_engineer owns .github/workflows/studio-ci.yml additions only. Run new deterministic tests in CI including Node tests after npm ci and targeted Rust regressions on a heavy Linux job. Preserve governance, concurrency, PR filters and action pinning. No baseline expansion.

### A. Authored source checkpoint, shared feature checkout

A1 technical_director owns t2a-ir/src/lib.rs, t2a-ir/src/design/{mod,brief}.rs and t2a-ir/tests/design.rs. Implement public t2a_ir::design::draft(prompt: &str) -> Result<Design, String> with Design { pub concept: String, pub model: String, pub summary: String } and validate source. Local procedural starter interprets categories, palette, height, build and props with honest vocabulary limits. Include only the selected builder via include_str!, wrapping as one editable import of three and export function createScene(). String data via serde_json. Never put prompt into executable source. Honor malformed input. Test executable single-file output, bad input, and parameter change.
A2 geometry_skeleton_engineer owns t2a-ir/src/design/{character,wardrobe}.js and product/sandbox-js/tests/design_character.test.mjs. A3 engine_export_engineer owns t2a-ir/src/design/vehicle.js and product/sandbox-js/tests/design_vehicle.test.mjs. A4 environment artist owns t2a-ir/src/design/environment.js and product/sandbox-js/tests/design_environment.test.mjs. Each file is plain JS function declarations without imports. Concatenate character then wardrobe. Provide function buildAsset(THREE, spec, detailed) returning a THREE.Scene. spec fields kind ("character", "vehicle", "environment", "prop"), primary and accent (#rrggbb strings), height (metres), build ("slim", "regular", "broad"), accessory ("backpack", "hat", "none"), style (string), seed (integer). Character also handles standalone prop. Use T2A_Part_ prefix at moving roots, named components, <=8 shared textured standard materials and modest geometry budgets for a fast first conversion. Procedural detail at multiple scales with strong silhouette and coherent art direction. No filesystem, web, random UUID dependencies or shaders needing unknown art. Node tests concatenate owned trusted JS with three from sandbox-js. Test centered pivots, geometry and shaded detail differences by deleting a wheel, zeroing a weight or removing the floor. See geom_kit.js:215.
A2 must share a single anatomical skeleton, natural finger/face details, fit wearable on different figures, continuous joint support loops and one-hot rigid parts. Unity names Hips, Spine, Chest, Neck, Head, Left/RightUpperArm, LowerArm, Hand, UpperLeg, LowerLeg, Foot, etc. A3 four wheel groups T2A_Part_Wheel_FL/FR/RL/RR with centered origins. A4 original walkable detailed scene with T2A_Part_Floor and at least one T2A_Part_Door pivot. Test new JS files with node --test from repo root. No node execution of AI-provided source.
### B. User entry points, after A1 freezes interfaces

B1 backend_infra_engineer owns t2a-runtime/src/{lib,design,design_agent}.rs and t2a-runtime/tests/design.rs. Shared async author(prompt: &str, use_codex: bool) -> Result<Design, String> and preview(source: &str, dir: &Path) -> Result<Vec<PathBuf>,String> under t2a_runtime::design. Capture actual SandboxSession::capture_live_views lit concept frames and close session on all paths (pipeline.rs:83). Explicit optional Codex integration using documented noninteractive read-only exec via PATH or user-selected executable, no shell interpolation, no project data or fallback, opt-in prompt only, bounded runtime/output, clean scratch directory, sanitized error. Validate returned concept and model as self-contained Three.js createScene modules through existing AST and sandbox policy. Provide copyable author brief and manual import for users without CLI. Prove malformed and no-provider cases. No live billed calls.
B2 engine_export_engineer owns t2a-cli/src/{main,args,design}.rs and t2a-cli/tests/design.rs. three2asset design --prompt TEXT --out PATH [--codex] [--preview] writes fresh concept.js, model.js, design metadata and requested views. No stale reuse or overwrites. Existing convert command is the next stage (commands.rs:20). Prove bad prompt, deterministic files and no overwrite.
B3 frontend_ui_engineer owns t2a-studio/src/{app,lib,state,state_actions,presets,menu_bar,dialogs,design,design_preview}.rs and t2a-studio/tests/design.rs. Visible File > New from Prompt, editable prompt, examples, local and explicit Codex choices, true concept preview and detail review in background, edit or bake, keyboard and error recovery. Retain previous editor and disk target on cancel or failure. Guard dirty edits and stale results, clear previous fixture associations on accept, keep narrow layout usable. Run offscreen tests following workbench_interactions.rs:1. Mutate cancel to discard an edit, or deliver a stale prompt after a newer one, and prove rejection.
B4 separate engine test engineer owns product/workers/unity/Editor/Three2AssetCheck.cs, product/workers/unity/verify_import.py and product/workers/unity/tests/test_verify_import.py. Use a new disposable project under out, only the selected FBX and generated textures, and Unity editor batchmode. Require nonempty imported meshes and materials, real UVs, nondegenerate data, connected bone/weight validation, actual limb deformation and return, wheel siblings or walkable collision as appropriate. Include an actionable JSON report. Mutate a required name to fail. No edits to existing Unity projects.

## 4. Checkpoints and command list

Baseline lead preserves only prior 32 named Studio files on feat/prompt-to-playable. Cold review before implementation. Run F in an isolated T3 worktree from the plan commit and A then B in the parent feature checkout. Merge reviewed commits locally, then exercise Unity, Blender and UIs with current binaries. Use a fresh integration lead after two checkpoints. No pushes by workers. New regressions must get a DEFECTS.md record and proof. Commands run separately at repo root in each applicable checkout.

~~~text
python -IB scripts/check_repository.py
python -IB scripts/done_contract.py ci-check
python -IB tools/rehab/test_verify_changes.py
python -IB tools/rehab/test_defects.py
python -IB tools/rehab/verify_changes.py --fix
python -IB tools/rehab/verify_changes.py --audit-defects
python -IB tools/rehab/anti_slop_lint.py --repo .
python -B -m unittest discover -s scripts
node scripts/comment_rules.ts --diff HEAD
node --test scripts/test_comment_rules.mjs
npm ci --prefix product/sandbox-js --offline
node --test product/sandbox-js/tests/*.test.mjs
cargo test --locked --offline -p t2a-export --test skin_binding --test moving_parts
cargo test --locked --offline -p t2a-qa --test view_integrity
cargo test --locked --offline -p t2a-ir --test design
cargo test --locked --offline -p t2a-runtime -p t2a-cli -p t2a-studio --test design
cargo test --workspace --locked --offline
cargo clippy --locked --offline -p t2a-studio --all-targets --no-deps -- -D warnings
cargo build --locked --offline --release -p t2a-cli -p t2a-studio
target/release/three2asset design --prompt "Tall slim teal explorer with a backpack" --out out/explorer --preview
target/release/three2asset convert out/explorer/model.js --out out/explorer-job --targets canonical-glb,unity,ue5 --res 1024 --ssaa 2 --capture-res 512
python -B -m unittest discover -s product/workers/unity/tests
python -B product/workers/unity/verify_import.py --help
~~~

## 5. Operating rules


- Read `plan.md` in full before acting; confirm dedicated working branch (never `main`/`master`/`develop`/`release/*`) and clean tree.
- **Zero Product Edits by Lead & Protected-Path Unlock Rule:** Lead writes **NO** product, test, linter, or skill code. Lead ONLY updates `plan.md`, runs verification/git inspection commands, and creates commits. Because `.rehab-lint.json`, `.rehab-baseline.json`, `.claude/settings.json`, `.pre-commit-config.yaml`, `tools/rehab`, locked tests/specs, and canonical `AGENTS.md`/`GEMINI.md` are locked in `protected_paths` against workers — and Claude Code `PreToolUse` hooks inherit session startup env rather than in-session `export` — perform Lead-only protected-path actions (`AGENTS.md`/`GEMINI.md` exemplar updates, commit-time `--ratchet-baseline`, or reverting rogue protected-file diffs) in a **separate Lead/human terminal outside Claude Code's worker hook** (never launch a worker-spawning session with `REHAB_ROLE=lead`). Workers MUST NEVER set `REHAB_ROLE=lead`.
- At each checkpoint, dispatch parallel tasks simultaneously with strict briefs naming: scope, **owned files and ONLY those**, exemplar `file:line`, zero-slop comment rule, active Engine Non-Destruction rules, proof command, report format, and **explicit ban on setting `REHAB_ROLE=lead`, writing to Git (read-only inspection is allowed), editing `plan.md`, touching `protected_paths`, or weakening existing tests**.
- **Primary Cross-Harness Read-Write Guard:** After EVERY worker returns, Lead runs `git status --porcelain` and `git diff --name-only`. Immediately reject/revert (with `REHAB_ROLE=lead` when reverting a protected path) any edit outside the worker's owned files or inside protected paths (`.rehab-lint.json`, `.rehab-baseline.json`, `.claude/settings.json`, `.pre-commit-config.yaml`, `tools/rehab`, locked tests, specs, canonical `AGENTS.md`/`GEMINI.md`).
- **Sole Committer (Path-Scoped Only) & Explicit Baseline Ratchet:** After all checkpoint tests and read-only full-repo lint checks pass, run `python tools/rehab/anti_slop_lint.py --repo . --baseline .rehab-baseline.json --ratchet-baseline` (`python3` on macOS/Linux; in a separate Lead/human terminal when Claude Code `PreToolUse` locks `.rehab-baseline.json`) **ONLY at checkpoint commit time** (NEVER inside worker hooks!) to shrink `.rehab-baseline.json` strictly downward, then commit ONLY via `git add -- <explicit-owned-files>` — NEVER `git add -A` or `git add .`.
- **Dynamic Amendment:** If anything unplanned surfaces, record it in `plan.md` BEFORE dispatching a worker.
- **Concrete Handoff Cap:** Stop and hand off to a fresh Lead session when harness context reaches **~50% OR after at most 2 checkpoints / 8 worker dispatches (whichever comes first)**. Write exact next checkpoint and state into `plan.md` before stopping.


Applicability. No baseline file exists, do not create one. On unrelated ignored scratch findings verify a clean tracked snapshot separately. Never revert earlier user work or a concurrent authorized lane. Amendments are logged by the coordinator in this plan. Isolated F evidence uses a sibling fidelity.json for consolidation to avoid merge conflicts. Child lead may use shared checkout workers within its own workspace only.

## 6. Proof

Run the specified negative controls in memory or a fresh disposable copy and record actual failures plus passing neighbors. For custom designs replace createScene with invalid ESM and check rejection. Do not modify protected suites or baselines. Inspect at least two character builds, a standalone prop, a vehicle, and a walkable scene. Prove replay with output hashes, inspect wireframes and actual renders. Cross-check Unity and re-imported FBX. Check quality gaps individually. Late defects remain open until reproduced, guarded, repaired and verified. Use an independent final evaluator through actual entry points. No automatic historical owner sign-off.

## 7. Review and execution record

Baseline 0aa3b52. Independent lead verified all 32 prerequisite UI files and 18 tests. Defect audit passed. The pre-feature --fix run required a new defect record. The same lead reproduced a sidebar state defect. Add B3 ownership of t2a-studio/src/activity_bar.rs, t2a-studio/tests/history_navigation.rs and .rehab/defects/history-navigation.json for this. Test Ctrl+B and Ctrl+F from History and ordinary Code, mutate by restoring stale show_history.

Cold review HOLD addressed before dispatch. These amendments control over earlier examples.

1. Preserve the decisions. A1 Design has three public Strings concept, model, summary and derives Debug, Clone, Serialize and Deserialize with deny_unknown_fields. Persist design.json and the two modules. Local design uses a single editable validated spec in a common JS source with const SPEC = <JSON>; on one line and const DETAILED = false; or true. Public t2a_ir::design::revise(concept: &str) -> Result<Design,String> regenerates from edited SPEC only, rejecting arbitrary code drift or out-of-bounds data. Public validate(design: &Design) -> Result<(),String>. AI authors use the same common body and switch, with manual import of the approved pair possible. Prove one revision preserves other choices, test markers inside data. B2 supports --from-concept and --from-design as exclusive alternatives to --prompt. B3 includes revise for supported starters. Never silently discard edits.
2. Preserve components. All builders return a Scene containing a named Group T2A_Assembly above ALL authored nodes. F2 recognizes both T2A_Assembly and T2A_Part_... and keeps every descendant submesh distinct with correct parent and pivot. Preserve merge defaults elsewhere. Compare source to decoded output in F2 test with a shared material static assembly, moving roots, oriented triangle corners, source UV1, seam splits, and material identity within 1e-5 after documented coordinate transforms. Mutate one UV and merge one static piece. Use solid floor volume to avoid existing studio floor filter.
3. Isolation. F1 builds runtime in a disposable copy using installed modules and copies only runtime.min.js. Add product/sandbox-js/src/{skeleton_extract,bridge_helpers}.mjs and t2a-geom/src/mesh_math.rs if needed. All role aliases explicitly mapped above and checked for disjoint paths. Isolated F writes own proof only in product/evidence/deliverables/prompt-to-playable/fidelity.json, not the plan. No root baseline file, skip --ratchet-baseline and keep full lint. F4 use named Rust tests that exist on F branch. F1 exposes any new functions via its exclusively owned lib.rs. F2 use the existing public glb_merge module or pipeline_export.rs wrapper.
4. Test the delivered Unity material workflow. B4 owns repairs to product/workers/blender/channel_packer.py and t2a-export/src/engine_scripts.rs, .rehab/defects/unity-import.json, plus new tests. Validate and use the shipped, reviewed Unity postprocessor source only in scratch, never execute arbitrary scripts found alongside user input. Verify texture binding, humanoid mapping and limb rest and bend behavior. Check FBX output and Blender export_report.json, fail missing evidence. Add Unity proof path below. No touching previous projects or changing project-wide import defaults.
5. Build order. Land A2 to A4 before compiling A1, with contract frozen here. B4 independent. Compile B1 before final B2 and B3 builds. Work may be drafted concurrently on independent files. CLI proof commands below for each pair of NAME and PROMPT. Run in fresh directories and fail if any required asset is missing.

~~~text
explorer   Tall slim teal explorer with a backpack
pilot      Short broad red pilot with a hat
prop       Orange backpack
vehicle    Blue sports car
room       Green abandoned industrial workshop

target/release/three2asset design --prompt "PROMPT" --out out/NAME --preview
target/release/three2asset convert out/NAME/model.js --out out/NAME-job --targets canonical-glb,unity,ue5 --res 1024 --ssaa 2 --capture-res 512
python -B product/workers/unity/verify_import.py --input out/NAME-job/presets/unity/asset_unity.fbx --kind character --out out/NAME-unity
python -IB -c "import json,pathlib,sys; p=pathlib.Path(sys.argv[1]); assert (p/'ue5/asset_ue5.fbx').stat().st_size and (p/'unity/asset_unity.fbx').stat().st_size; r=json.loads((p/'export_report.json').read_text()); assert r['ok'] and all(r['roundtrip'][t] and all(x['ok'] for x in r['roundtrip'][t]) for t in ('unity','ue5'))" out/NAME-job/presets
~~~

Choose --kind character for both people, prop for backpack, vehicle for car, environment for room. Coordinator performs final application verification and collects reports. A/B leads may put separate machine-readable evidence in authoring.json and integration.json by the plan. No copying or reverting cross-lane files. Commit named paths only.

Evidence-driven amendments. F1 and F2 handle transformed marked subtrees together in their existing ownership. Initial scales of 1.1 lost parents and approximate mesh reuse introduced a 1e-4 corner mismatch. The F integration lead may append the missing cargo test --locked -p t2a-geom --lib skin_binding workflow step after F4 hands off the workflow. F1 must retain the new geometry checks in CI.

Provisional QA detected overlapping surfaces, disconnected trim and shared edge contacts in the original builders. A follow-up repair wave C may change only the corresponding A2, A3, A4 JS and new tests for that category, with .rehab/defects/design-{character,vehicle,environment}.json per category. Verify both default concept and detailed art with Blender. The coordinator owns custom Meridian Quay input and independent end-to-end diagnostics under ignored out/prompt-to-playable. The independent contact probe runs node out/prompt-to-playable/inspect-builder.mjs <name> and blender -b --factory-startup --python-exit-code 1 -P out/prompt-to-playable/inspect-builder.py -- <name> on trusted repo templates only. Originals remain under pass1 for failure evidence. This probe supplements real export and import.

C0. Coordinator's small repair lane covers product/crates/t2a-ir/src/analyzer.rs:142, new product/crates/t2a-ir/tests/utf8_analysis.rs and .rehab/defects/unicode-jsx-lookahead.json. B1 found that a valid less-than expression followed by multibyte text can break byte slicing. Restore the old slice as mutation and require a failure. B lead owns .rehab/defects/design-cli-flags.json and its CLI proof. After F handoff add the design, history_navigation, design_agent, utf8_analysis and Unity Python tests to CI. B4 check the early explorer import failure on BellowsPocket_brass_mesh. Verify with the real editor and a deliberately missing or invalid bind.

F5. On original WebGPU physical extension regression, F lead authorized to assign one serialized shader_baker_engineer with product/sandbox-js/src/{capture,capture_helpers,material_meta,bake_webgpu,bake_webgpu_jfa}.mjs, product/crates/t2a-export/src/{glb_extensions,glb_materials}.rs, product/crates/t2a-gpu/src/{finalize,finalize_meta}.rs, product/sandbox-js/tests/physical_parity.test.mjs, product/crates/t2a-runtime/tests/physical_parity.rs, .rehab/defects/physical-parity.json and product/assets/sandbox/runtime.min.js only after F1 returns bundle ownership. Reproduce cargo test --locked --offline -p t2a-runtime --test adversarial_regressions e2e_webgpu_canvas_textures_all_physical_extensions_and_transmission using frames 06 and 07. Fix real shading or renderer translation differences, compare all 14. Do not change renderer choice, thresholds or protected tests. Mutate a physical channel and confirm failure, then run workspace checks.

B4 returned. B lead owns two comment-only corrections in product/workers/unity/Editor/Three2AssetCheck.cs and product/workers/unity/verify_import.py to conform to the strict WHY rule. Rerun Node and rehab gates from physical Git root, as the workspace junction can mislead both tools.

C execution. The committed A tests are locked. C1 character.js, wardrobe.js, new product/sandbox-js/tests/contact_character.test.mjs and .rehab/defects/design-character.json. C2 vehicle.js, new contact_vehicle.test.mjs and .rehab/defects/design-vehicle.json. C3 environment.js, new contact_environment.test.mjs and .rehab/defects/design-environment.json. The JS builder directory is product/crates/t2a-ir/src/design. Run all five trusted checks by name against the exact revised source, then the existing and new Node tests, and cargo test --offline --locked -p t2a-ir. The incoming lead verifies C0 independently before committing owned C0 paths and C1-3 paths. Keep evidence in sibling geometry.json. Preserve all A tests including output hashes. Coordinator handles CI and final combined validation.

F6. F lead may address nonuniform skinned world normals with the F1 skin lane and one new test and .rehab/defects/skinned-normals.json, respecting the single runtime bundle writer after F5. No normalization or tolerance changes that mask drift. Formalize supported transform checks if exact conversion proves infeasible. Coordinator may land the independently exercised C0 first to unblock B1. A reports that its final characters, backpack and room now pass the source probe. C1/3 validate those claims and add durable regression controls. Avoid disturbing already-correct templates.
