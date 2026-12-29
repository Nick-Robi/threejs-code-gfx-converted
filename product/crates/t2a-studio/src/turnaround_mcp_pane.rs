use std::{collections::HashSet, hash::{BuildHasher, RandomState}, time::{Duration, Instant}};
use egui::{Context, ScrollArea, Ui};
use serde_json::{json, Value};
use t2a_ir::flagship::{interpret_flagship, FlagshipSpec};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};

use crate::backend::StudioBackend;
use crate::creator_pane::{heading, refresh};
use crate::creator_state::McpLogEntry;
use crate::icons::IconKind;
use crate::theme::{badge_chip, palette_for, popover_frame, primary_cta_button, secondary_icon_button};
use crate::{CreatorStudioState, StudioState};

type Call = (Value, oneshot::Sender<Value>);

#[derive(Clone)]
struct DesignSnapshot { spec: FlagshipSpec, prompt: String }

impl DesignSnapshot {
    fn matches(&self, c: &CreatorStudioState) -> bool {
        self.spec == c.spec && self.prompt == c.prompt
    }

    fn restore(self, c: &mut CreatorStudioState) {
        c.spec = self.spec;
        c.prompt = self.prompt;
        c.colors.clear();
    }
}

#[derive(Default)]
pub(crate) struct Bridge {
    inbox: Option<mpsc::Receiver<Call>>,
    expires: Option<Instant>,
    session: Option<String>,
    attempts: u8,
    used_nonces: HashSet<String>,
    undo: Vec<(DesignSnapshot, DesignSnapshot)>,
    error: Option<String>,
}

fn hmac_sha256_hex(key: &[u8], msg: &[u8]) -> String {
    let digest = |bytes: &[u8]| -> [u8; 32] {
        let hex = t2a_ir::sha256_hex(bytes);
        std::array::from_fn(|i| u8::from_str_radix(&hex[2*i..2*i+2], 16).expect("SHA-256 hex"))
    };
    let mut block = [0u8; 64];
    if key.len() > 64 { block[..32].copy_from_slice(&digest(key)); }
    else { block[..key.len()].copy_from_slice(key); }
    let inner = digest(&[&block.map(|b| b ^ 0x36)[..], msg].concat());
    t2a_ir::sha256_hex(&[&block.map(|b| b ^ 0x5c)[..], &inner].concat())
}

pub fn compute_bridge_proof(code: &str, role: &str, nonce: &str) -> String {
    hmac_sha256_hex(code.as_bytes(), format!("three2asset/mcp/v1/{role}/{nonce}").as_bytes())
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() { return false; }
    let diff = a.bytes().zip(b.bytes()).fold(0u8, |diff, (x, y)| diff | (x ^ y));
    std::hint::black_box(diff) == 0
}

fn token() -> String {
    let random = RandomState::new();
    let entropy = [0u8,1,2,3].map(|n| random.hash_one(n));
    t2a_ir::sha256_hex(bytemuck::cast_slice(&entropy))
}

impl CreatorStudioState {
    fn audit(&mut self, action: &str, outcome: &str) {
        if self.mcp_command_log.len() >= 128 { self.mcp_command_log.remove(0); }
        self.mcp_command_log.push(McpLogEntry {
            action: action.chars().take(32).collect(), outcome: outcome.chars().take(64).collect(),
        });
    }

    pub fn generate_pairing_code(&mut self) -> String { self.generate_pairing_code_with_ttl(Duration::from_secs(300)) }

    pub fn generate_pairing_code_with_ttl(&mut self, ttl: Duration) -> String {
        let ttl = ttl.min(Duration::from_secs(300));
        let hex = token().to_ascii_uppercase();
        let code = format!("T2A-{}-{}", &hex[..4], &hex[4..8]);
        self.mcp_pairing_code = Some(code.clone());
        self.bridge.session = None;
        self.bridge.undo.clear();
        self.bridge.attempts = 0;
        self.bridge.expires = Some(Instant::now() + ttl);
        self.audit("Pairing code", &format!("Issued · {}s", ttl.as_secs()));
        code
    }

    pub fn set_control_allowed(&mut self, allow: bool) {
        self.mcp_control_allowed = self.mcp_enabled && allow;
        self.audit("Permissions", if self.mcp_control_allowed { "Control allowed" } else { "Inspect only" });
    }

    pub fn set_bridge(&mut self, enabled: bool, backend: &StudioBackend, ctx: Context) {
        self.mcp_enabled = false;
        self.mcp_control_allowed = false;
        self.mcp_pairing_code = None;
        self.bridge = Bridge::default();
        if !enabled { self.audit("Bridge", "Disabled"); return; }
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, self.mcp_port))
            .and_then(|l| { l.set_nonblocking(true)?; Ok(l) });
        let listener = match listener {
            Ok(l) => l,
            Err(e) => { self.bridge.error = Some(format!("Cannot start bridge · {e}")); return; }
        };
        if let Ok(addr) = listener.local_addr() { self.mcp_port = addr.port(); }
        let (tx, rx) = mpsc::channel(4);
        self.bridge.inbox = Some(rx);
        self.mcp_enabled = true;
        self.audit("Bridge", "Inspect only");
        backend.runtime.spawn(async move {
            let Ok(listener) = tokio::net::TcpListener::from_std(listener) else { return };
            loop {
                let incoming = tokio::select! {
                    _ = tx.closed() => return,
                    request = listener.accept() => request,
                };
                let Ok((mut socket, _)) = incoming else { break };
                let serve = async {
                    let mut line = String::new();
                    BufReader::new((&mut socket).take(16384)).read_line(&mut line).await.ok()?;
                    if !line.ends_with('\n') { return None; }
                    let request = serde_json::from_str(&line).ok()?;
                    let (reply, answer) = oneshot::channel();
                    tx.send((request, reply)).await.ok()?;
                    ctx.request_repaint();
                    let response = answer.await.ok()?;
                    socket.write_all(format!("{response}\n").as_bytes()).await.ok()
                };
                tokio::select! {
                    _ = tx.closed() => return,
                    _ = tokio::time::timeout(Duration::from_secs(3), serve) => (),
                }
            }
        });
    }

    fn require_session(&self, args: &Value) -> Result<(), &'static str> {
        let valid = self.bridge.session.as_deref().zip(args["sessionId"].as_str()).is_some_and(|(id, got)| constant_time_eq(id, got));
        valid.then_some(()).ok_or("Valid sessionId required")
    }

    fn pair(&mut self, args: &Value) -> Result<Value, &'static str> {
        match args["action"].as_str().unwrap_or("pair") {
            "status" => Ok(json!({"paired":self.bridge.session.is_some(),"pending":self.mcp_pairing_code.is_some(),
                "permission":if self.mcp_control_allowed { "control" } else { "inspect" }})),
            "disconnect" => {
                self.require_session(args)?;
                self.bridge.session = None;
                self.mcp_control_allowed = false;
                Ok(json!({"paired":false}))
            }
            "pair" => {
                let code = self.mcp_pairing_code.as_ref().ok_or("Generate a code in Studio")?;
                let nonce = args["nonce"].as_str().unwrap_or_default().trim();
                let proof = args["proofHex"].as_str().unwrap_or_default().to_ascii_lowercase();
                let expired = self.bridge.expires.is_none_or(|end| Instant::now() >= end);
                if expired || args.get("code").is_some() || !(8..=128).contains(&nonce.len())
                    || args.get("role").is_some_and(|role| role != "bridge")
                    || self.bridge.used_nonces.contains(nonce) || proof.len() != 64
                    || !constant_time_eq(&proof, &compute_bridge_proof(code, "bridge", nonce)) {
                    self.bridge.attempts += 1;
                    if expired || self.bridge.attempts >= 5 { self.mcp_pairing_code = None; self.bridge.expires = None; }
                    return Err("Invalid or expired pairing proof");
                }
                let counter = compute_bridge_proof(code, "studio", nonce);
                self.mcp_pairing_code = None;
                self.bridge.expires = None;
                self.bridge.used_nonces.insert(nonce.into());
                self.bridge.session = Some(token());
                Ok(json!({"paired":true,"sessionId":self.bridge.session,"studioProofHex":counter,
                    "permission":if self.mcp_control_allowed { "control" } else { "inspect" }}))
            }
            _ => Err("Manage pairing and permissions in Studio"),
        }
    }
}

fn dispatch(state: &mut StudioState, backend: &StudioBackend, req: &Value) -> Result<Value, &'static str> {
    let args = &req["arguments"];
    let c = &mut state.creator;
    match req["tool"].as_str() {
        Some("t2a_studio_pair") => return c.pair(args),
        Some("t2a_studio_command") if args["action"] == "disconnect" => return c.pair(args),
        Some("t2a_studio_command") => (),
        _ => return Err("Unknown Studio tool"),
    }
    c.require_session(args)?;
    let action = args["action"].as_str().ok_or("Missing action")?;
    match action {
        "inspect" | "get_state" | "ping" | "status" => return Ok(json!({"spec":c.spec,"control":c.mcp_control_allowed})),
        "journal" | "list_journal" => return Ok(json!({"entries":c.mcp_command_log.iter()
            .map(|e| json!({"action":e.action,"outcome":e.outcome})).collect::<Vec<_>>()})),
        _ if !c.mcp_control_allowed => return Err("Inspect only"),
        _ => (),
    }
    if !state.can_generate() || !state.is_creator_source() || state.has_open_modal() {
        return Err("Studio is busy or has no active creator design");
    }
    let c = &mut state.creator;
    let before = DesignSnapshot { spec: c.spec.clone(), prompt: c.prompt.clone() };
    let payload = &args["payload"];
    let mut next = before.clone();
    next.spec = match action {
        "undo" => {
            let (previous, expected) = c.bridge.undo.last().ok_or("Nothing to undo")?;
            if !expected.matches(c) { return Err("Design changed locally"); }
            next.prompt.clone_from(&previous.prompt);
            previous.spec.clone()
        }
        "generate" => {
            next.prompt = payload["prompt"].as_str().ok_or("Missing prompt")?.to_owned();
            interpret_flagship(&next.prompt)
        }
        "set_lighting" | "set_wardrobe" | "set_palette" | "set_spec" => {
            let mut spec = json!(before.spec);
            let target = match action {
                "set_lighting" => &mut spec["shading"],
                "set_wardrobe" => &mut spec["wardrobe"],
                "set_palette" => &mut spec["palette"],
                _ => &mut spec,
            };
            for (key, value) in payload.as_object().ok_or("Expected an object")? {
                target[key] = value.clone();
            }
            serde_json::from_value(spec).map_err(|_| "Invalid fields")?
        }
        _ => return Err("Unsupported action"),
    };
    next.spec.validate().map_err(|_| "Invalid design")?;
    if action == "undo" { c.bridge.undo.pop(); }
    else {
        if c.bridge.undo.len() >= 32 { c.bridge.undo.remove(0); }
        c.bridge.undo.push((before, next.clone()));
    }
    next.restore(c);
    refresh(state, backend, true);
    Ok(json!({"ok":true,"spec":state.creator.spec}))
}

pub fn poll_bridge(ctx: &Context, state: &mut StudioState, backend: &StudioBackend) {
    let c = &mut state.creator;
    if !c.mcp_enabled { return; }
    if let Some(expiry) = c.bridge.expires {
        let ttl = expiry.saturating_duration_since(Instant::now());
        if ttl.is_zero() {
            c.mcp_pairing_code = None;
            c.bridge.expires = None;
        } else if c.mcp_pairing_code.is_some() { ctx.request_repaint_after(ttl.min(Duration::from_secs(1))); }
    }
    let Some(inbox) = c.bridge.inbox.as_mut() else { return };
    match inbox.try_recv() {
        Ok((req, reply)) if !reply.is_closed() => {
            let action = req["arguments"]["action"].as_str().unwrap_or("Pair");
            let response = match dispatch(state, backend, &req) {
                Ok(v) => { state.creator.audit(action, "Accepted"); json!({"result":v}) }
                Err(e) => { state.creator.audit(action, e); json!({"error":e}) }
            };
            let _ = reply.send(response);
        }
        Err(mpsc::error::TryRecvError::Disconnected) => c.set_bridge(false, backend, ctx.clone()),
        _ => (),
    }
}

pub fn show_bridge(ctx: &Context, state: &mut StudioState, backend: &StudioBackend) {
    if !state.creator.mcp_open { return; }
    let p = palette_for(state.theme_grade);
    let editable = state.can_generate() && state.is_creator_source();
    let c = &mut state.creator;
    let mut undo = false;
    let modal = egui::Modal::new(egui::Id::unique("studio_bridge")).frame(popover_frame(p)).show(ctx, |ui| {
        ui.set_width((ctx.content_rect().width() - 70.).clamp(240., 470.));
        ui.set_max_height((ctx.content_rect().height() - 70.).clamp(170., 630.));
        ui.horizontal(|ui| {
            ui.heading("Studio MCP Bridge");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() { c.mcp_open = false; }
            });
        });
        ScrollArea::vertical().max_height((ctx.content_rect().height() - 120.).max(120.)).show(ui, |ui| {
            ui.separator();
            let mut enabled = c.mcp_enabled;
            if ui.checkbox(&mut enabled, format!("Enable bridge · 127.0.0.1:{}", c.mcp_port)).changed() {
                c.set_bridge(enabled, backend, ctx.clone());
            }
            if let Some(error) = &c.bridge.error { ui.colored_label(p.fail, error); }
            ui.add_enabled_ui(c.mcp_enabled, |ui| {
                let mut control = c.mcp_control_allowed;
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut control, false, "Inspect Only");
                    ui.selectable_value(&mut control, true, "Allow Control");
                });
                if control != c.mcp_control_allowed { c.set_control_allowed(control); }
                if primary_cta_button(ui, p, "Generate One-Time Pairing Code").clicked() { c.generate_pairing_code(); }
                if let (Some(code), Some(end)) = (&c.mcp_pairing_code, c.bridge.expires) {
                    ui.horizontal_wrapped(|ui| {
                        ui.monospace(code);
                        ui.weak(format!("Expires in {}s", end.saturating_duration_since(Instant::now()).as_secs()));
                        if ui.button("Copy code").clicked() { ctx.copy_text(code.clone()); }
                    });
                }
                if c.bridge.session.is_some() { ui.colored_label(p.pass, "Client paired"); }
            });
            ui.separator();
            let config = json!({"mcpServers":{"three2asset":{"command":"three2asset","args":["mcp"],
                "env":{"T2A_STUDIO_TCP_ADDR":format!("127.0.0.1:{}", c.mcp_port)}}}});
            if secondary_icon_button(ui, p, IconKind::Copy, "Copy MCP client config", false).clicked() {
                ctx.copy_text(config.to_string());
            }
            ui.monospace(config.to_string());
            ui.weak("Use three2asset mcp with t2a_studio_pair (action pair). Send a fresh nonce and HMAC-SHA256 proofHex, then verify studioProofHex. Never send the code.");
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.strong("Command & undo log");
                if c.bridge.undo.last().is_some_and(|(_, expected)| expected.matches(c)) {
                    undo = ui.add_enabled(editable, egui::Button::new("Undo last edit")).clicked();
                }
            });
            if c.mcp_command_log.is_empty() { ui.weak("No commands this session."); }
            for entry in c.mcp_command_log.iter().rev() {
                ui.columns(2, |cols| {
                    cols[0].label(&entry.action);
                    cols[1].weak(&entry.outcome);
                });
            }
        });
    });
    if modal.should_close() { c.mcp_open = false; }
    if undo {
        let Some((previous, _)) = c.bridge.undo.pop() else { return };
        previous.restore(c);
        c.audit("Local undo", "Restored design");
        refresh(state, backend, true);
    }
}

pub fn show_turnaround(ui: &mut Ui, state: &mut StudioState, backend: &StudioBackend) {
    let p = palette_for(state.theme_grade);
    ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        heading(ui, state, IconKind::Camera, "8-view turnaround");
        let diag = state.measured_scene_diagnostics();
        let character = diag.as_ref().is_some_and(|d| d.bone_count > 0)
            || (state.creator.spec.category == "character" && state.is_creator_source());
        if let Some(d) = diag.as_ref().filter(|_| character) {
            ui.heading(format!("{:.1} cm   ·   {:.2} heads", d.height_cm, d.head_ratio));
            ui.horizontal_wrapped(|ui| { for (name, cm) in state.landmarks_from_diagnostics(Some(d)) { ui.monospace(format!("{name} {cm:.1}")); } });
        }
        if state.is_creator_source() { crate::wardrobe_panel::strip(ui, &state.creator.spec.palette, character); }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            crate::physics_lighting_panel::draw_export_badges(ui, state, character);
            let topology = diag.as_ref().map_or_else(|| "Topology pending".into(), |d| format!(
                "{} tris · {} joints · {} degen · {} non-manifold",
                d.triangle_count, d.bone_count, d.degenerate_faces, d.non_manifold_edges
            ));
            badge_chip(ui, &topology, p.bg_card, p.ink_primary, p.border);
        });
        ui.horizontal_wrapped(|ui| {
            if state.creator.export.is_some() || state.creator.sheet.is_some() || state.is_running_job { ui.spinner(); }
            else if state.is_creator_source() && primary_cta_button(ui, p, "Render 8 views").clicked() {
                crate::physics_lighting_panel::start_sheet(state, backend);
            }
            if ui.button("Load sheet…").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Turnaround", &["png"]).pick_file() {
                    state.creator.sheet = None;
                    state.creator.turnaround_png_path = Some(path);
                    state.textures.remove("turnaround");
                }
            }
        });
        let path = state.creator.turnaround_png_path.clone()
            .or_else(|| state.creator.last_export_dir.as_ref().map(|d| d.join("turnaround/turnaround_sheet.png")).filter(|p| p.is_file()))
            .or_else(|| state.loaded_job.as_ref().map(|j| j.job_dir.join("turnaround/turnaround_sheet.png")).filter(|p| p.is_file()));
        if let Some(path) = path {
            if ui.small_button("Copy PNG path").on_hover_text(path.display().to_string()).clicked() {
                ui.ctx().copy_text(path.display().to_string());
            }
            if !state.textures.contains_key("turnaround") {
                if let Some(img) = crate::job_loader::load_png_as_color_image(&path) {
                    state.textures.insert("turnaround".into(), ui.ctx().load_texture("turnaround", img, Default::default()));
                }
            }
            if let Some(texture) = state.textures.get("turnaround") {
                ui.add(egui::Image::new(texture).fit_to_exact_size(texture.resolution_vec2() * (ui.available_width()/texture.resolution_vec2().x)));
            } else { ui.colored_label(p.fail, "Could not read this PNG."); }
        } else { ui.weak("Render a design or open a turnaround_sheet.png to inspect the calibrated views."); }
    });
}

#[cfg(test)]
#[path = "audit_studio_bridge.rs"]
mod audit_studio_bridge;
