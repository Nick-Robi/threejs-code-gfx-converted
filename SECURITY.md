# Security Policy

## Supported Versions

| Version | Supported |
|---|---|
| `0.2.x` | Yes |

## Reporting a Vulnerability

Please report security issues privately through GitHub Security Advisories rather than opening a public issue:

- **Advisory URL:** https://github.com/Nick-Robi/threejs-code-gfx-converted/security/advisories/new

Include reproduction inputs, affected crate or endpoint (`t2a-sandbox`, `t2a-server`, `t2a-cli`, `t2a-studio`), and security impact.

## Security Model & Sandbox Boundaries

- **Offline Chromium sandbox (`t2a-sandbox`):** Scene evaluation serves code over an ephemeral `127.0.0.1` loopback server while Chromium blocks external network requests via `--host-resolver-rules` and CDP `Fetch.requestPaused`.
- **Path & import boundaries:** Multi-file `./` and `../` module resolution is bounded to local project roots, and `asset_audit` / export helpers operate strictly on local outputs.
- **No generative network calls:** Three2Asset compiles scene math and shaders locally without calling remote image or mesh generation APIs.
