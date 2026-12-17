# Contributing to Three2Asset

Thanks for helping improve **Three2Asset**! Contributions across the Rust workspace, offline Chromium sandbox baker, Blender export adapters, React Three Fiber `.tsx` generator, and documentation are welcome.

## Prerequisites

- **Rust toolchain** (`cargo`, Rust `1.85+`)
- **Python 3.12+** and **Node 24+** (for governance scripts and comment-rule checks)
- **Chromium, Chrome, or Edge** (headless sandbox reference capture)
- Optional recommended tools: **`gltfpack` 1.3** (`meshoptimizer`) and **Blender 5.2 LTS** (`5.2.3 LTS`)

## Local Verification Commands

Before opening a pull request, run the workspace governance and unit test checks:

```sh
python scripts/check_repository.py
python scripts/done_contract.py validate
python scripts/done_contract.py ci-check
python tools/rehab/anti_slop_lint.py --repo .
python -m unittest discover -s scripts -p "test_*.py" -v
node --test scripts/test_comment_rules.mjs
```

When modifying Rust crates under `product/`:

```sh
cargo test --workspace
cargo build --release -p t2a-cli -p t2a-studio
```

## Code Comment Rules

Code comments follow the strict single-line `WHY(<kind>):` policy documented in [GEMINI.md](GEMINI.md) and `.agents/rules/code-comments.md` (`spec`, `platform`, `perf`, `invariant`, `compat`, `<= 160` chars; no block comments, JSDoc, or docstrings in `scripts/` or `product/`). Verify with:

```sh
node scripts/comment_rules.ts --strict <changed-files>
```

## Pull Request Guidelines

- Keep the Chromium sandbox strictly offline (`127.0.0.1` loopback, external URLs blocked).
- Never modify linear baking invariants (`NoToneMapping`, `msaa_samples = 0`, `RGBA32F` JFA dilation, sRGB only on BaseColor and Emissive) without updating 14-view parity tests.
- Run `git diff --check` to ensure zero trailing whitespace or conflict markers.
