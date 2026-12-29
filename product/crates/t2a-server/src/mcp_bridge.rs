use std::collections::{hash_map::RandomState, HashSet};
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use t2a_ir::sha256_hex;

use crate::error::ApiError;

pub const PAIRING_TTL_SECS: u64 = 300;
const PROOF_DOMAIN: &str = "three2asset/mcp/v1";
const MAX_JOURNAL_ENTRIES: usize = 256;
static ENTROPY_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BridgeRole { Bridge, Studio }

impl BridgeRole {
    pub const fn as_str(self) -> &'static str { match self { Self::Bridge => "bridge", Self::Studio => "studio" } }
    pub const fn counterpart(self) -> Self { match self { Self::Bridge => Self::Studio, Self::Studio => Self::Bridge } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BridgePermission { Inspect, Control }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingChallenge { pub code: String, pub expires_in_sec: u64, pub permission: BridgePermission }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairRequest {
    #[serde(default = "default_bridge_role")] pub role: BridgeRole,
    pub nonce: String,
    pub proof_hex: String,
}

fn default_bridge_role() -> BridgeRole { BridgeRole::Bridge }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairResponse { pub paired: bool, pub session_id: String, pub role: BridgeRole, pub permission: BridgePermission, pub studio_proof_hex: String }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicPairedSession { pub role: BridgeRole, pub permission: BridgePermission, pub paired_at_epoch_ms: u64 }

struct PairedSession { session_id: String, public: PublicPairedSession }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandJournalEntry { pub id: String, pub seq: u64, pub action: String, pub before_state: Value, pub after_state: Value, pub timestamp_epoch_ms: u64, pub undone: bool }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeCommandRequest {
    pub session_id: Option<String>,
    pub action: String,
    #[serde(default)] pub payload: Value,
    pub readonly: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeCommandResponse {
    pub ok: bool,
    pub action: String,
    pub result: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub journal_entry_id: Option<String>,
    pub journal_len: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeStatusResponse {
    pub paired: bool,
    pub has_pending_code: bool,
    pub permission: BridgePermission,
    pub busy: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_session: Option<PublicPairedSession>,
    pub journal_len: usize,
    pub undoable_count: usize,
    pub studio_state: Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeError {
    NoPendingCode, CodeExpired, InvalidNonce(String), InvalidProof, NotPaired,
    SessionMismatch, PermissionDenied(String), StudioBusy, NothingToUndo,
}

impl std::fmt::Display for BridgeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPendingCode => write!(f, "no active pairing code"),
            Self::CodeExpired => write!(f, "pairing code expired"),
            Self::InvalidNonce(msg) => write!(f, "invalid nonce: {msg}"),
            Self::InvalidProof => write!(f, "HMAC-SHA256 role proof verification failed"),
            Self::NotPaired => write!(f, "bridge is not paired with Studio"),
            Self::SessionMismatch => write!(f, "sessionId does not match active paired session"),
            Self::PermissionDenied(msg) => write!(f, "permission denied: {msg}"),
            Self::StudioBusy => write!(f, "Studio is busy; edit commands rejected"),
            Self::NothingToUndo => write!(f, "no undoable command entries available"),
        }
    }
}

impl From<BridgeError> for ApiError {
    fn from(err: BridgeError) -> Self {
        match err {
            BridgeError::NoPendingCode | BridgeError::CodeExpired | BridgeError::InvalidProof =>
                Self { status: StatusCode::UNAUTHORIZED, code: "PAIRING_FAILED", message: err.to_string() },
            BridgeError::NotPaired | BridgeError::SessionMismatch =>
                Self { status: StatusCode::UNAUTHORIZED, code: "NOT_PAIRED", message: err.to_string() },
            BridgeError::PermissionDenied(_) => Self::forbidden(err.to_string()),
            BridgeError::StudioBusy => Self { status: StatusCode::CONFLICT, code: "STUDIO_BUSY", message: err.to_string() },
            BridgeError::InvalidNonce(_) | BridgeError::NothingToUndo => Self::bad_request(err.to_string()),
        }
    }
}

struct PendingPairing { code: String, expires_at: Instant, attempts: u8 }

struct BridgeInner {
    pending: Option<PendingPairing>,
    used_nonces: HashSet<String>,
    permission: BridgePermission,
    busy: bool,
    session: Option<PairedSession>,
    journal: Vec<CommandJournalEntry>,
    next_seq: u64,
    studio_state: Value,
}

impl BridgeInner {
    fn require_session(&self, session_id: Option<&str>) -> Result<(), BridgeError> {
        let session = self.session.as_ref().ok_or(BridgeError::NotPaired)?;
        let sid = session_id.filter(|s| !s.trim().is_empty()).ok_or(BridgeError::SessionMismatch)?;
        constant_time_eq(session.session_id.as_bytes(), sid.as_bytes()).then_some(()).ok_or(BridgeError::SessionMismatch)
    }
    fn reset_pairing(&mut self) {
        self.session = None;
        self.pending = None;
        self.permission = BridgePermission::Inspect;
    }
}

#[derive(Clone)]
pub struct McpBridge {
    inner: Arc<Mutex<BridgeInner>>,
    command_gate: Arc<tokio::sync::Mutex<()>>,
}

impl Default for McpBridge { fn default() -> Self { Self::new() } }

impl McpBridge {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(BridgeInner {
                pending: None, used_nonces: HashSet::new(), permission: BridgePermission::Inspect,
                busy: false, session: None, journal: Vec::new(), next_seq: 1,
                studio_state: json!({ "activeScene": null, "lighting": "khronos-pbr-neutral", "wardrobe": {} }),
            })),
            command_gate: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    pub fn start_pairing(&self, permission: BridgePermission) -> PairingChallenge {
        self.start_pairing_with_ttl(permission, Duration::from_secs(PAIRING_TTL_SECS))
    }

    pub fn start_pairing_with_ttl(&self, permission: BridgePermission, ttl: Duration) -> PairingChallenge {
        let ttl = ttl.min(Duration::from_secs(PAIRING_TTL_SECS));
        let code = generate_uuid_v4();
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.permission = permission;
        g.session = None;
        g.pending = Some(PendingPairing { code: code.clone(), expires_at: Instant::now() + ttl, attempts: 0 });
        PairingChallenge { code, expires_in_sec: ttl.as_secs(), permission }
    }

    pub fn pair(&self, req: PairRequest) -> Result<PairResponse, BridgeError> {
        let nonce = req.nonce.trim();
        if nonce.len() < 8 || nonce.len() > 128 {
            return Err(BridgeError::InvalidNonce("nonce must be 8..=128 characters".into()));
        }
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.used_nonces.contains(nonce) {
            return Err(BridgeError::InvalidNonce("replayed nonce".into()));
        }
        let pending = g.pending.as_mut().ok_or(BridgeError::NoPendingCode)?;
        if Instant::now() >= pending.expires_at {
            g.pending = None;
            return Err(BridgeError::CodeExpired);
        }
        let expected = compute_role_proof(&pending.code, req.role, nonce);
        if !constant_time_eq(expected.as_bytes(), req.proof_hex.trim().to_ascii_lowercase().as_bytes()) {
            pending.attempts = pending.attempts.saturating_add(1);
            if pending.attempts >= 5 { g.pending = None; }
            return Err(BridgeError::InvalidProof);
        }
        let studio_proof_hex = compute_role_proof(&pending.code, req.role.counterpart(), nonce);
        // WHY(invariant): Discard `pending` immediately after verification so one-time pairing codes cannot be replayed.
        g.pending = None;
        g.used_nonces.insert(nonce.to_string());
        let session_id = generate_uuid_v4();
        let permission = g.permission;
        let public = PublicPairedSession { role: req.role, permission, paired_at_epoch_ms: now_epoch_ms() };
        g.session = Some(PairedSession { session_id: session_id.clone(), public });
        Ok(PairResponse { paired: true, session_id, role: req.role, permission, studio_proof_hex })
    }

    pub fn set_permission(&self, permission: BridgePermission) -> BridgeStatusResponse {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.permission = permission;
        if let Some(s) = g.session.as_mut() { s.public.permission = permission; }
        snapshot_status(&g)
    }

    pub fn set_busy(&self, busy: bool) -> BridgeStatusResponse { self.set_studio_busy(busy) }

    pub fn set_studio_busy(&self, busy: bool) -> BridgeStatusResponse {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.busy = busy;
        snapshot_status(&g)
    }

    pub fn disconnect(&self) -> BridgeStatusResponse {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.reset_pairing();
        snapshot_status(&g)
    }

    pub fn disconnect_session(&self, session_id: Option<&str>) -> Result<BridgeStatusResponse, BridgeError> {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.require_session(session_id)?;
        g.reset_pairing();
        Ok(snapshot_status(&g))
    }

    pub fn status(&self) -> BridgeStatusResponse {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.pending.as_ref().is_some_and(|p| Instant::now() >= p.expires_at) { g.pending = None; }
        snapshot_status(&g)
    }

    pub async fn execute_command(&self, req: BridgeCommandRequest) -> Result<BridgeCommandResponse, BridgeError> {
        let _gate = self.command_gate.lock().await;
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.require_session(req.session_id.as_deref())?;
        let action = req.action.trim().to_string();
        // WHY(invariant): Derive read-only status solely from `action` so a client `readonly` flag cannot bypass `Inspect` checks.
        let result = match action.as_str() {
            "disconnect" => { g.reset_pairing(); json!({ "paired": false }) }
            "journal" | "list_journal" => json!({ "entries": g.journal }),
            "status" => serde_json::to_value(snapshot_status(&g)).unwrap_or(Value::Null),
            "inspect" | "get_state" | "ping" => json!({ "studioState": g.studio_state, "permission": g.permission }),
            _ => return execute_edit(&mut g, action, req.payload),
        };
        Ok(BridgeCommandResponse { ok: true, action, result, journal_entry_id: None, journal_len: g.journal.len() })
    }
}

fn execute_edit(g: &mut BridgeInner, action: String, payload: Value) -> Result<BridgeCommandResponse, BridgeError> {
    if g.permission != BridgePermission::Control {
        return Err(BridgeError::PermissionDenied("Inspect mode blocks edit commands; switch to Control mode".into()));
    }
    if g.busy { return Err(BridgeError::StudioBusy); }
    if action == "undo" {
        let entry = g.journal.iter_mut().rev().find(|e| !e.undone).ok_or(BridgeError::NothingToUndo)?;
        entry.undone = true;
        let (restored, entry_id) = (entry.before_state.clone(), entry.id.clone());
        g.studio_state = restored.clone();
        return Ok(BridgeCommandResponse { ok: true, action, result: json!({ "undoneEntryId": entry_id, "studioState": restored }), journal_entry_id: Some(entry_id), journal_len: g.journal.len() });
    }
    let before_state = g.studio_state.clone();
    apply_state_mutation(&mut g.studio_state, &action, &payload);
    if let Some(session) = &g.session {
        redact_session_fields(&mut g.studio_state, &session.session_id);
    }
    let after_state = g.studio_state.clone();
    let seq = g.next_seq;
    g.next_seq += 1;
    let id = format!("cmd-{seq:06}");
    g.journal.push(CommandJournalEntry { id: id.clone(), seq, action: action.clone(), before_state, after_state: after_state.clone(), timestamp_epoch_ms: now_epoch_ms(), undone: false });
    let excess = g.journal.len().saturating_sub(MAX_JOURNAL_ENTRIES);
    g.journal.drain(..excess);
    Ok(BridgeCommandResponse { ok: true, action, result: json!({ "studioState": after_state }), journal_entry_id: Some(id), journal_len: g.journal.len() })
}

fn apply_state_mutation(state: &mut Value, action: &str, payload: &Value) {
    if let Some(obj) = state.as_object_mut() {
        obj.insert("lastAction".into(), Value::String(action.into()));
        if let Some(patch) = payload.as_object() {
            for (k, v) in patch { obj.insert(k.clone(), v.clone()); }
        } else if !payload.is_null() {
            obj.insert(action.into(), payload.clone());
        }
    }
}

fn redact_session_fields(state: &mut Value, sid: &str) {
    if let Some(fields) = state.as_object_mut() {
        fields.retain(|key, value| !key.contains(sid) && !value.to_string().contains(sid));
    }
}

fn snapshot_status(g: &BridgeInner) -> BridgeStatusResponse {
    let mut studio_state = g.studio_state.clone();
    if let Some(session) = &g.session {
        redact_session_fields(&mut studio_state, &session.session_id);
    }
    BridgeStatusResponse {
        paired: g.session.is_some(), has_pending_code: g.pending.is_some(), permission: g.permission, busy: g.busy,
        active_session: g.session.as_ref().map(|s| s.public.clone()), journal_len: g.journal.len(),
        undoable_count: g.journal.iter().filter(|e| !e.undone).count(), studio_state,
    }
}

pub fn compute_role_proof(code: &str, role: BridgeRole, nonce: &str) -> String {
    hmac_sha256_hex(code.as_bytes(), format!("{PROOF_DOMAIN}/{}/{nonce}", role.as_str()).as_bytes())
}

pub fn hmac_sha256_hex(key: &[u8], message: &[u8]) -> String {
    // WHY(spec): RFC 2104 HMAC-SHA256 binds key and role/nonce payload using 64-byte SHA-256 blocks.
    let mut key_block = [0u8; 64];
    if key.len() > 64 { key_block[..32].copy_from_slice(&sha256_bytes(key)); } else { key_block[..key.len()].copy_from_slice(key); }
    let (mut ipad, mut opad) = ([0x36u8; 64], [0x5cu8; 64]);
    for i in 0..64 { ipad[i] ^= key_block[i]; opad[i] ^= key_block[i]; }
    let mut inner = Vec::with_capacity(64 + message.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(message);
    let mut outer = Vec::with_capacity(96);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&sha256_bytes(&inner));
    sha256_hex(&outer)
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() { return false; }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) { diff |= x ^ y; }
    std::hint::black_box(diff) == 0
}

fn sha256_bytes(bytes: &[u8]) -> [u8; 32] {
    let hex = sha256_hex(bytes);
    let raw = hex.as_bytes();
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = (hex_nibble(raw[i * 2]) << 4) | hex_nibble(raw[i * 2 + 1]);
    }
    out
}

fn hex_nibble(b: u8) -> u8 {
    match b { b'0'..=b'9' => b - b'0', b'a'..=b'f' => b - b'a' + 10, b'A'..=b'F' => b - b'A' + 10, _ => 0 }
}

pub fn generate_uuid_v4() -> String {
    let mut seed = Vec::with_capacity(48);
    let seq = ENTROPY_COUNTER.fetch_add(1, Ordering::Relaxed);
    seed.extend_from_slice(&seq.to_le_bytes());
    seed.extend_from_slice(&now_epoch_ms().to_le_bytes());
    for i in 0u64..4 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(seq.wrapping_add(i));
        seed.extend_from_slice(&h.finish().to_le_bytes());
    }
    let mut b = [0u8; 16];
    b.copy_from_slice(&sha256_bytes(&seed)[..16]);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    format!("{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}", b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15])
}

fn now_epoch_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}
