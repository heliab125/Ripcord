//! Application state, shell layout and background message handling.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

use eframe::egui::{self, Color32, RichText};
use ripcord::{
    config::{
        AppConfig, ControlSettings, CredentialsStore, EnvFileStore, HudAnchor, HudStyle,
        MemoryStore, ModelEdit, ProviderConfig, RecordingSettings, SkinId, UiSettings,
        WindowAuthorization, WindowAuthorizationStore,
        persist::{save_control_settings, save_model_edit, save_recording_settings, save_ui_settings},
    },
    control::{ActionPacing, ExecutionMode, SessionState},
    daemon::{DaemonStatus, IpcRequest},
    models::ModelInfo,
    telemetry::{HistoryRecord, JsonlLedger, UsageSummary},
    window_capture::{self, WindowDescriptor},
};
use crate::backend::{self, BgMessage, BridgeProcess, HostRegistration};

pub const ACCENT: Color32 = Color32::from_rgb(232, 130, 52);
pub const GREEN: Color32 = Color32::from_rgb(92, 190, 120);
pub const RED: Color32 = Color32::from_rgb(220, 86, 86);
pub const YELLOW: Color32 = Color32::from_rgb(226, 188, 92);
pub const MUTED: Color32 = Color32::from_rgb(150, 156, 168);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Overview,
    Providers,
    Models,
    Credentials,
    Control,
    VoiceHud,
    Activity,
    Memory,
    Windows,
    Integrations,
    Doctor,
    Toml,
}

impl Page {
    pub const ALL: [Page; 12] = [
        Page::Overview,
        Page::Providers,
        Page::Models,
        Page::Credentials,
        Page::Control,
        Page::VoiceHud,
        Page::Activity,
        Page::Memory,
        Page::Windows,
        Page::Integrations,
        Page::Doctor,
        Page::Toml,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Page::Overview => "Visão geral",
            Page::Providers => "Provedores",
            Page::Models => "Modelos & Rotas",
            Page::Credentials => "Credenciais",
            Page::Control => "Controle",
            Page::VoiceHud => "Voz & HUD",
            Page::Activity => "Atividade",
            Page::Memory => "Memória",
            Page::Windows => "Captura de janela",
            Page::Integrations => "Integrações",
            Page::Doctor => "Diagnóstico",
            Page::Toml => "Config. TOML",
        }
    }

    pub fn from_arg(arg: &str) -> Option<Self> {
        match arg.trim().to_ascii_lowercase().as_str() {
            "overview" | "visao-geral" | "visão-geral" | "inicio" | "início" => {
                Some(Page::Overview)
            }
            "providers" | "provedores" => Some(Page::Providers),
            "models" | "modelos" | "routes" | "rotas" => Some(Page::Models),
            "credentials" | "credenciais" => Some(Page::Credentials),
            "control" | "controle" => Some(Page::Control),
            "voice" | "voz" | "hud" | "voice-hud" | "voz-hud" => Some(Page::VoiceHud),
            "activity" | "atividade" | "history" | "historico" | "histórico" | "tasks"
            | "tarefas" => Some(Page::Activity),
            "memory" | "memoria" | "memória" => Some(Page::Memory),
            "windows" | "janelas" | "window" | "window-capture" | "captura-janela" => {
                Some(Page::Windows)
            }
            "integrations" | "integracoes" | "integrações" => Some(Page::Integrations),
            "doctor" | "diagnostico" | "diagnóstico" => Some(Page::Doctor),
            "toml" | "config" | "config-toml" => Some(Page::Toml),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Success,
    Error,
}

#[derive(Clone, Debug)]
pub struct Notice {
    pub kind: NoticeKind,
    pub text: String,
}

#[derive(Clone, Debug)]
pub enum ConfirmAction {
    RemoveProvider(String),
    RemoveCredential(String),
    ForgetMemory(usize),
    StopDaemon,
    ResetSession,
    RestoreControlDefaults,
    RevokeAllWindows,
}

#[derive(Clone, Debug)]
pub struct ConfirmDialog {
    pub title: String,
    pub message: String,
    pub action: ConfirmAction,
}

#[derive(Clone, Debug)]
pub enum TestState {
    Running,
    Done(Result<ripcord::config::ProviderProbeResult, String>),
}

#[derive(Clone)]
pub struct ProviderForm {
    pub original: Option<String>,
    pub base: ProviderConfig,
    pub name: String,
    pub kind: String,
    pub protocol: String,
    pub endpoint: String,
    pub model: String,
    pub api_key_env: String,
    pub credential_name: String,
    pub thinking: Option<bool>,
    pub reasoning_effort: String,
    pub timeout_secs: String,
    pub vision_max_edge: String,
    pub vision_detail: String,
    pub error: Option<String>,
}

impl ProviderForm {
    pub fn new() -> Self {
        Self {
            original: None,
            base: ProviderConfig::default(),
            name: String::new(),
            kind: "openai-compat".into(),
            protocol: String::new(),
            endpoint: String::new(),
            model: String::new(),
            api_key_env: String::new(),
            credential_name: String::new(),
            thinking: None,
            reasoning_effort: String::new(),
            timeout_secs: String::new(),
            vision_max_edge: String::new(),
            vision_detail: String::new(),
            error: None,
        }
    }

    pub fn from_existing(name: &str, provider: &ProviderConfig) -> Self {
        Self {
            original: Some(name.to_owned()),
            base: provider.clone(),
            name: name.to_owned(),
            kind: provider.kind.clone(),
            protocol: provider.protocol.clone().unwrap_or_default(),
            endpoint: provider.endpoint.clone().unwrap_or_default(),
            model: provider.model.clone().unwrap_or_default(),
            api_key_env: provider.api_key_env.clone().unwrap_or_default(),
            credential_name: provider.credential_name.clone().unwrap_or_default(),
            thinking: provider.thinking,
            reasoning_effort: provider.reasoning_effort.clone().unwrap_or_default(),
            timeout_secs: provider
                .timeout_secs
                .map(|value| value.to_string())
                .unwrap_or_default(),
            vision_max_edge: provider
                .vision_max_edge
                .map(|value| value.to_string())
                .unwrap_or_default(),
            vision_detail: provider.vision_detail.clone().unwrap_or_default(),
            error: None,
        }
    }

    pub fn build(&self) -> Result<(String, ProviderConfig), String> {
        let name = self.name.trim().to_owned();
        if name.is_empty() {
            return Err("Informe um nome para o provedor.".into());
        }
        let kind = self.kind.trim().to_owned();
        if kind.is_empty() {
            return Err("Informe o tipo (kind) do provedor.".into());
        }
        let mut provider = self.base.clone();
        provider.kind = kind;
        provider.protocol = optional_text(&self.protocol);
        provider.endpoint = optional_text(&self.endpoint);
        provider.model = optional_text(&self.model);
        provider.api_key_env = optional_text(&self.api_key_env);
        provider.credential_name = optional_text(&self.credential_name);
        provider.thinking = self.thinking;
        provider.reasoning_effort = optional_text(&self.reasoning_effort);
        provider.timeout_secs = parse_optional_number(&self.timeout_secs, "timeout_secs")?;
        provider.vision_max_edge = parse_optional_number(&self.vision_max_edge, "vision_max_edge")?;
        provider.vision_detail = optional_text(&self.vision_detail);
        Ok((name, provider))
    }
}

pub fn optional_text(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn parse_optional_number<T: std::str::FromStr>(
    value: &str,
    label: &str,
) -> Result<Option<T>, String> {
    let Some(text) = optional_text(value) else {
        return Ok(None);
    };
    text.parse::<T>()
        .map(Some)
        .map_err(|_| format!("Valor inválido em {label}: {text}"))
}

pub fn suggested_endpoint(kind: &str) -> &'static str {
    match kind {
        "openai-compat" | "openai-responses" | "openai-decisions" | "openai-transcribe"
        | "openai-grounding" => "https://api.openai.com/v1",
        "anthropic" => "https://api.anthropic.com/v1",
        "deepseek-chat" => "https://api.deepseek.com",
        "gemini-http" => "https://generativelanguage.googleapis.com",
        "gemini-live" => "wss://generativelanguage.googleapis.com",
        "ollama" => "http://127.0.0.1:11434",
        "qwen-omni-realtime" => "wss://dashscope.aliyuncs.com",
        "sglang-omni" => "http://127.0.0.1:30000/v1",
        "systemone" => "http://127.0.0.1:8000/v1/systemone",
        _ => "",
    }
}

#[derive(Clone)]
pub struct RouteDraft {
    pub role: &'static str,
    pub provider: String,
    pub model: String,
    pub error: Option<String>,
}

pub fn build_route_drafts(config: &AppConfig) -> Vec<RouteDraft> {
    config
        .routing
        .iter()
        .map(|(role, route)| RouteDraft {
            role,
            provider: route.provider().to_owned(),
            model: match route {
                ripcord::config::RoleRoute::WithModel { model, .. } => model.clone(),
                ripcord::config::RoleRoute::Named(_) => String::new(),
            },
            error: None,
        })
        .collect()
}

#[derive(Clone)]
pub struct ControlForm {
    pub mode: ExecutionMode,
    pub pacing: ActionPacing,
    pub action_block_enabled: bool,
    pub wake_enabled: bool,
    pub wake_words: String,
    pub early_asr_ms: u64,
    pub min_silence_ms: u64,
    pub min_speech_ms: u64,
    pub budget_enabled: bool,
    pub budget_usd: f64,
    pub model_timeout_enabled: bool,
    pub model_timeout_secs: u64,
    pub monitor_id: String,
}

impl ControlForm {
    pub fn from_settings(control: &ControlSettings) -> Self {
        Self {
            mode: control.execution_mode,
            pacing: control.pacing,
            action_block_enabled: control.action_block_enabled,
            wake_enabled: control.wake_enabled,
            wake_words: control.wake_words.join(", "),
            early_asr_ms: control.early_asr_ms,
            min_silence_ms: control.min_silence_ms,
            min_speech_ms: control.min_speech_ms,
            budget_enabled: control.max_session_micro_usd.is_some(),
            budget_usd: control
                .max_session_micro_usd
                .map(|micro| micro as f64 / 1_000_000.0)
                .unwrap_or(1.0),
            model_timeout_enabled: control.model_timeout_secs.is_some(),
            model_timeout_secs: control.model_timeout_secs.unwrap_or(120),
            monitor_id: control.monitor_id.clone().unwrap_or_default(),
        }
    }

    pub fn apply(&self, base: &ControlSettings) -> ControlSettings {
        let mut control = base.clone();
        control.execution_mode = self.mode;
        control.pacing = self.pacing;
        control.action_block_enabled = self.action_block_enabled;
        control.wake_enabled = self.wake_enabled;
        control.wake_words = self
            .wake_words
            .split(',')
            .map(str::trim)
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect();
        control.early_asr_ms = self.early_asr_ms;
        control.min_silence_ms = self.min_silence_ms;
        control.min_speech_ms = self.min_speech_ms;
        control.max_session_micro_usd = if self.budget_enabled {
            Some((self.budget_usd.max(0.0) * 1_000_000.0).round().max(1.0) as u64)
        } else {
            None
        };
        control.model_timeout_secs = if self.model_timeout_enabled {
            Some(self.model_timeout_secs.max(1))
        } else {
            None
        };
        control.monitor_id = optional_text(&self.monitor_id);
        control
    }
}

#[derive(Clone)]
pub struct UiForm {
    pub locale: Option<String>,
    pub hud_style: HudStyle,
    pub hud_anchor: HudAnchor,
    pub hud_scale_enabled: bool,
    pub hud_scale: f32,
    pub skin: String,
    pub motion_trail: bool,
}

impl UiForm {
    pub fn from_settings(ui: &UiSettings) -> Self {
        Self {
            locale: ui.locale.clone(),
            hud_style: ui.hud_style,
            hud_anchor: ui.hud_anchor,
            hud_scale_enabled: ui.hud_scale.is_some(),
            hud_scale: ui.hud_scale.unwrap_or(1.0),
            skin: ui.skin.as_str().to_owned(),
            motion_trail: ui.motion_trail,
        }
    }

    pub fn apply(&self, base: &UiSettings) -> Result<UiSettings, String> {
        let mut ui = base.clone();
        ui.locale = optional_text(self.locale.as_deref().unwrap_or(""));
        ui.hud_style = self.hud_style;
        ui.hud_anchor = self.hud_anchor;
        ui.hud_scale = if self.hud_scale_enabled {
            Some(self.hud_scale.clamp(0.5, 3.0))
        } else {
            None
        };
        let skin = optional_text(&self.skin).ok_or("Informe o skin (ex.: default).")?;
        ui.skin = SkinId::try_from(skin).map_err(|_| "Skin inválido".to_owned())?;
        ui.motion_trail = self.motion_trail;
        Ok(ui)
    }
}

#[derive(Clone)]
pub struct RecordingForm {
    pub output_dir: String,
    pub include_hud: bool,
    pub max_disk_enabled: bool,
    pub max_disk_mb: u64,
}

impl RecordingForm {
    pub fn from_settings(settings: &RecordingSettings) -> Self {
        Self {
            output_dir: settings.output_dir.clone().unwrap_or_default(),
            include_hud: settings.include_hud,
            max_disk_enabled: settings.max_disk_mb.is_some(),
            max_disk_mb: settings.max_disk_mb.unwrap_or(4096),
        }
    }

    pub fn apply(&self) -> RecordingSettings {
        RecordingSettings {
            output_dir: optional_text(&self.output_dir),
            include_hud: self.include_hud,
            max_disk_mb: self.max_disk_enabled.then_some(self.max_disk_mb.max(1)),
        }
    }
}

#[derive(Clone, Default)]
pub struct MemoryState {
    pub loaded: bool,
    pub loaded_profile: String,
    pub revision: Option<ripcord::config::MemoryRevision>,
    pub entries: Vec<String>,
    pub add_text: String,
    pub filter: String,
    pub pending_forget: Option<usize>,
    pub error: Option<String>,
    pub path: Option<PathBuf>,
}

pub struct RipcordApp {
    pub config_path: PathBuf,
    pub config_arg: Option<PathBuf>,
    pub config_dir: PathBuf,
    pub config: AppConfig,
    pub config_error: Option<String>,
    pub config_exists: bool,
    pub env_store: EnvFileStore,
    pub stored_credentials: Vec<String>,
    pub page: Page,
    pub tx: Sender<BgMessage>,
    pub rx: Receiver<BgMessage>,
    pub notice: Option<Notice>,
    pub confirm: Option<ConfirmDialog>,

    // Daemon/session
    pub status: Option<DaemonStatus>,
    pub daemon_error: Option<String>,
    pub status_inflight: bool,
    pub last_status_poll: Instant,
    pub daemon_action_inflight: bool,

    // Providers
    pub provider_form: Option<ProviderForm>,
    pub provider_tests: HashMap<String, TestState>,
    pub discovered_models: BTreeMap<String, Vec<ModelInfo>>,
    pub discover_errors: BTreeMap<String, String>,
    pub discover_running: HashSet<String>,
    pub provider_search: String,

    // Routes
    pub route_drafts: Vec<RouteDraft>,

    // Credentials
    pub cred_name: String,
    pub cred_value: String,
    pub cred_confirm: String,
    pub cred_error: Option<String>,

    // Control / UI / recording
    pub control_form: ControlForm,
    pub ui_form: UiForm,
    pub recording_form: RecordingForm,

    // Raw TOML
    pub toml_text: String,
    pub toml_loaded: bool,
    pub toml_dirty: bool,
    pub toml_validation: Option<Result<String, String>>,

    // Activity
    pub usage: Option<UsageSummary>,
    pub history: Vec<HistoryRecord>,
    pub activity_error: Option<String>,
    pub activity_loaded: bool,
    pub activity_days: usize,

    // Memory
    pub memory: MemoryState,

    // Single-window capture authorizations
    pub window_list: Vec<WindowDescriptor>,
    pub window_auths: Vec<WindowAuthorization>,
    pub windows_loaded: bool,
    pub windows_error: Option<String>,
    pub windows_filter: String,

    // Integrations / bridge
    pub hosts: Vec<HostRegistration>,
    pub hosts_loaded: bool,
    pub connect_inflight: bool,
    pub connect_headless: bool,
    pub connect_observe_only: bool,
    pub bridge: BridgeProcess,
    pub bridge_probe_at: Instant,
    pub bridge_port_open: bool,

    // Doctor
    pub doctor_report: Option<serde_json::Value>,
    pub doctor_error: Option<String>,
    pub doctor_loading: bool,
    pub doctor_loaded_once: bool,
    pub logs: Vec<String>,
    pub logs_loaded: bool,
    pub logs_error: Option<String>,
}

impl RipcordApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config_path: PathBuf,
        config_arg: Option<PathBuf>,
        initial_page: Page,
    ) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = Color32::from_rgb(15, 17, 21);
        visuals.window_fill = Color32::from_rgb(24, 27, 33);
        visuals.extreme_bg_color = Color32::from_rgb(10, 12, 15);
        visuals.faint_bg_color = Color32::from_rgb(28, 31, 38);
        visuals.selection.bg_fill = Color32::from_rgb(190, 96, 30);
        cc.egui_ctx.set_visuals(visuals);
        cc.egui_ctx.style_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 6.0);
            style.spacing.button_padding = egui::vec2(10.0, 5.0);
        });

        let config_dir = backend::config_root();
        let env_store = EnvFileStore::new(backend::env_file_path());
        let (config, config_error, config_exists) = backend::load_config(&config_path);
        let stored_credentials = env_store.names().unwrap_or_default();
        let control_form = ControlForm::from_settings(&config.control);
        let ui_form = UiForm::from_settings(&config.ui);
        let recording_form = RecordingForm::from_settings(&config.recording);
        let route_drafts = build_route_drafts(&config);
        let (tx, rx) = mpsc::channel();
        backend::spawn_status_poll(tx.clone());
        let notice = config_error
            .as_ref()
            .map(|error| Notice {
                kind: NoticeKind::Error,
                text: format!("Configuração inválida em {}: {error}", config_path.display()),
            });
        Self {
            config_path,
            config_arg,
            config_dir,
            config,
            config_error,
            config_exists,
            env_store,
            stored_credentials,
            page: initial_page,
            tx,
            rx,
            notice,
            confirm: None,
            status: None,
            daemon_error: None,
            status_inflight: true,
            last_status_poll: Instant::now(),
            daemon_action_inflight: false,
            provider_form: None,
            provider_tests: HashMap::new(),
            discovered_models: BTreeMap::new(),
            discover_errors: BTreeMap::new(),
            discover_running: HashSet::new(),
            provider_search: String::new(),
            route_drafts,
            cred_name: String::new(),
            cred_value: String::new(),
            cred_confirm: String::new(),
            cred_error: None,
            control_form,
            ui_form,
            recording_form,
            toml_text: String::new(),
            toml_loaded: false,
            toml_dirty: false,
            toml_validation: None,
            usage: None,
            history: Vec::new(),
            activity_error: None,
            activity_loaded: false,
            activity_days: 7,
            memory: MemoryState::default(),
            window_list: Vec::new(),
            window_auths: Vec::new(),
            windows_loaded: false,
            windows_error: None,
            windows_filter: String::new(),
            hosts: Vec::new(),
            hosts_loaded: false,
            connect_inflight: false,
            connect_headless: false,
            connect_observe_only: false,
            bridge: BridgeProcess::new(backend::DEFAULT_BRIDGE_PORT),
            bridge_probe_at: Instant::now() - Duration::from_secs(10),
            bridge_port_open: false,
            doctor_report: None,
            doctor_error: None,
            doctor_loading: false,
            doctor_loaded_once: false,
            logs: Vec::new(),
            logs_loaded: false,
            logs_error: None,
        }
    }

    pub fn notice(&mut self, kind: NoticeKind, text: impl Into<String>) {
        self.notice = Some(Notice {
            kind,
            text: text.into(),
        });
    }

    pub fn notice_info(&mut self, text: impl Into<String>) {
        self.notice(NoticeKind::Info, text);
    }

    pub fn notice_success(&mut self, text: impl Into<String>) {
        self.notice(NoticeKind::Success, text);
    }

    pub fn notice_error(&mut self, text: impl Into<String>) {
        self.notice(NoticeKind::Error, text);
    }

    pub fn send_ipc(&mut self, label: impl Into<String>, request: IpcRequest) {
        backend::spawn_ipc_action(self.tx.clone(), label, request);
    }

    pub fn poll_status_now(&mut self) {
        if !self.status_inflight {
            self.status_inflight = true;
            self.last_status_poll = Instant::now();
            backend::spawn_status_poll(self.tx.clone());
        }
    }

    pub fn sync_forms_from_config(&mut self) {
        self.control_form = ControlForm::from_settings(&self.config.control);
        self.ui_form = UiForm::from_settings(&self.config.ui);
        self.recording_form = RecordingForm::from_settings(&self.config.recording);
        self.route_drafts = build_route_drafts(&self.config);
    }

    fn reset_transient_views(&mut self) {
        self.memory.loaded = false;
        self.activity_loaded = false;
        self.toml_loaded = false;
        self.toml_dirty = false;
        self.toml_validation = None;
        self.hosts_loaded = false;
    }

    pub fn reload_config(&mut self) {
        let exists = self.config_path.exists();
        self.config_exists = exists;
        if exists {
            match std::fs::read_to_string(&self.config_path)
                .map_err(|error| format!("Não foi possível ler a configuração: {error}"))
                .and_then(|text| {
                    AppConfig::from_toml_str(&text)
                        .map_err(|error| format!("Configuração inválida: {error}"))
                }) {
                Ok(config) => {
                    self.config = config;
                    self.config_error = None;
                    self.sync_forms_from_config();
                }
                Err(error) => self.config_error = Some(error),
            }
        } else {
            self.config = AppConfig::default();
            self.config_error = None;
            self.sync_forms_from_config();
        }
        self.stored_credentials = self.env_store.names().unwrap_or_default();
        self.reset_transient_views();
    }

    pub fn apply_saved_config(&mut self, config: AppConfig) {
        self.config = config;
        self.config_error = None;
        self.config_exists = true;
        self.sync_forms_from_config();
        self.memory.loaded = false;
        self.activity_loaded = false;
        self.toml_loaded = false;
        self.toml_dirty = false;
        self.toml_validation = None;
        self.hosts_loaded = false;
    }

    pub fn refresh_hosts(&mut self) {
        self.hosts = backend::HOSTS
            .iter()
            .copied()
            .map(backend::host_registration)
            .collect();
        self.hosts_loaded = true;
    }

    pub fn window_auth_store(&self) -> WindowAuthorizationStore {
        WindowAuthorizationStore::new(self.config_dir.join("window-authorizations.json"))
    }

    pub fn refresh_windows(&mut self) {
        self.windows_loaded = true;
        let store = self.window_auth_store();
        let mut errors = Vec::new();
        match store.list() {
            Ok(entries) => self.window_auths = entries,
            Err(error) => {
                self.window_auths.clear();
                errors.push(format!("Autorizações: {error}"));
            }
        }
        match window_capture::list_windows() {
            Ok(windows) => self.window_list = windows,
            Err(error) => {
                self.window_list.clear();
                errors.push(format!("Janelas: {error}"));
            }
        }
        self.windows_error = if errors.is_empty() {
            None
        } else {
            Some(errors.join(" · "))
        };
    }

    pub fn ensure_toml_loaded(&mut self) {
        if self.toml_loaded {
            return;
        }
        match backend::read_config_text(&self.config_path) {
            Ok(text) => {
                self.toml_text = text;
                self.toml_loaded = true;
                self.toml_dirty = false;
                self.toml_validation = None;
            }
            Err(error) => self.notice_error(error),
        }
    }

    pub fn validate_toml_text(&mut self) -> bool {
        match AppConfig::from_toml_str(&self.toml_text) {
            Ok(config) => {
                self.toml_validation = Some(Ok(format!(
                    "TOML válido — {} provedor(es), brain = {}",
                    config.providers.len(),
                    config.routing.brain.provider()
                )));
                true
            }
            Err(error) => {
                self.toml_validation = Some(Err(error.to_string()));
                false
            }
        }
    }

    pub fn save_toml(&mut self) {
        match backend::save_toml_text(&self.config_path, &self.toml_text, true) {
            Ok((config, backup)) => {
                self.config = config;
                self.config_error = None;
                self.config_exists = true;
                self.sync_forms_from_config();
                self.memory.loaded = false;
                self.activity_loaded = false;
                self.hosts_loaded = false;
                self.toml_dirty = false;
                self.toml_loaded = true;
                self.toml_validation = Some(Ok(format!(
                    "TOML válido — {} provedor(es)",
                    self.config.providers.len()
                )));
                self.notice_success(match backup {
                    Some(path) => format!("Configuração salva. Backup: {}", path.display()),
                    None => "Configuração salva.".into(),
                });
            }
            Err(error) => {
                self.toml_validation = Some(Err(error.clone()));
                self.notice_error(format!("Não foi possível salvar: {error}"));
            }
        }
    }

    pub fn load_activity(&mut self) {
        self.activity_loaded = true;
        let ledger = match JsonlLedger::new(backend::telemetry_dir()) {
            Ok(ledger) => ledger,
            Err(error) => {
                self.activity_error = Some(format!("Telemetria indisponível: {error}"));
                return;
            }
        };
        self.activity_error = None;
        match ledger.usage_summary(self.activity_days) {
            Ok(summary) => self.usage = Some(summary),
            Err(error) => {
                self.usage = None;
                self.activity_error = Some(format!("Uso: {error}"));
            }
        }
        match ledger.history_records(self.activity_days) {
            Ok(records) => self.history = records,
            Err(error) => {
                self.history.clear();
                self.activity_error = Some(format!("Histórico: {error}"));
            }
        }
    }

    pub fn memory_store(&self) -> Result<MemoryStore, String> {
        MemoryStore::new(&self.config_dir, &self.config.memory.profile)
            .map_err(|error| error.to_string())
    }

    pub fn memory_ensure_loaded(&mut self) {
        let profile = self.config.memory.profile.as_str().to_owned();
        if self.memory.loaded && self.memory.loaded_profile == profile {
            return;
        }
        match self.memory_store() {
            Ok(store) => {
                self.memory.path = Some(store.path().to_path_buf());
                match store.load() {
                    Ok(snapshot) => {
                        self.memory.entries =
                            snapshot.text.lines().map(str::to_owned).collect();
                        self.memory.revision = Some(snapshot.revision);
                        self.memory.loaded_profile = snapshot.profile.as_str().to_owned();
                        self.memory.error = None;
                        self.memory.pending_forget = None;
                        self.memory.loaded = true;
                    }
                    Err(error) => {
                        self.memory.error = Some(format!("Não foi possível carregar a memória: {error}"));
                        self.memory.loaded = true;
                    }
                }
            }
            Err(error) => {
                self.memory.error = Some(error);
                self.memory.loaded = true;
            }
        }
    }

    pub fn memory_refresh(&mut self) {
        self.memory.loaded = false;
        self.memory_ensure_loaded();
    }

    pub fn memory_add(&mut self) {
        let entry = self.memory.add_text.trim().to_owned();
        if entry.is_empty() {
            self.memory.error = Some("Digite uma entrada antes de adicionar.".into());
            return;
        }
        if entry.contains(['\r', '\n']) {
            self.memory.error = Some("Cada entrada deve ocupar uma única linha.".into());
            return;
        }
        let result = (|| -> Result<(), String> {
            let store = self.memory_store()?;
            let snapshot = store.load().map_err(|error| error.to_string())?;
            let mut lines: Vec<&str> = snapshot.text.lines().collect();
            lines.push(entry.as_str());
            store
                .replace(snapshot.revision, &lines.join("\n"))
                .map(|_| ())
                .map_err(|error| error.to_string())
        })();
        match result {
            Ok(()) => {
                self.memory.add_text.clear();
                self.memory_refresh();
                self.notice_success("Entrada adicionada à memória.");
                if self.status.is_some() {
                    self.send_ipc("Recarregar memória", IpcRequest::MemoryReload);
                }
            }
            Err(error) => self.memory.error = Some(error),
        }
    }

    pub fn memory_forget(&mut self, index: usize) {
        let result = (|| -> Result<(), String> {
            let store = self.memory_store()?;
            let snapshot = store.load().map_err(|error| error.to_string())?;
            let mut lines: Vec<&str> = snapshot.text.lines().collect();
            if index >= lines.len() {
                return Err("Entrada não existe mais; recarregue a memória.".into());
            }
            lines.remove(index);
            store
                .replace(snapshot.revision, &lines.join("\n"))
                .map(|_| ())
                .map_err(|error| error.to_string())
        })();
        match result {
            Ok(()) => {
                self.memory_refresh();
                self.notice_success("Entrada esquecida.");
                if self.status.is_some() {
                    self.send_ipc("Recarregar memória", IpcRequest::MemoryReload);
                }
            }
            Err(error) => {
                self.memory.error = Some(error);
                self.memory_refresh();
            }
        }
    }

    pub fn handle_messages(&mut self, ctx: &egui::Context) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                BgMessage::Status(result) => {
                    self.status_inflight = false;
                    match result {
                        Ok(Some(status)) => {
                            self.status = Some(status);
                            self.daemon_error = None;
                        }
                        Ok(None) => {
                            self.status = None;
                            self.daemon_error = None;
                        }
                        Err(error) => {
                            self.status = None;
                            self.daemon_error = Some(error);
                        }
                    }
                }
                BgMessage::Action { label, result } => {
                    self.daemon_action_inflight = false;
                    match result {
                        Ok(text) => self.notice_success(format!("{label}: {text}")),
                        Err(error) => self.notice_error(format!("{label}: {error}")),
                    }
                    self.last_status_poll = Instant::now() - Duration::from_secs(3);
                }
                BgMessage::DaemonStart(result) => {
                    self.daemon_action_inflight = false;
                    match result {
                        Ok(text) => {
                            self.notice_success(text);
                            self.poll_status_now();
                        }
                        Err(error) => self.notice_error(format!("Iniciar daemon: {error}")),
                    }
                }
                BgMessage::ProviderTest { name, result } => {
                    let parsed = result.and_then(|value| {
                        serde_json::from_value::<ripcord::config::ProviderProbeResult>(value)
                            .map_err(|error| error.to_string())
                    });
                    self.provider_tests.insert(name, TestState::Done(parsed));
                }
                BgMessage::Discover { provider, result } => {
                    self.discover_running.remove(&provider);
                    match result {
                        Ok(models) => {
                            let count = models.len();
                            self.discovered_models.insert(provider.clone(), models);
                            self.discover_errors.remove(&provider);
                            self.notice_success(format!(
                                "{count} modelo(s) encontrados em `{provider}`."
                            ));
                        }
                        Err(error) => {
                            self.discover_errors.insert(provider.clone(), error.clone());
                            self.notice_error(format!("Buscar modelos em `{provider}`: {error}"));
                        }
                    }
                }
                BgMessage::Doctor(result) => {
                    self.doctor_loading = false;
                    self.doctor_loaded_once = true;
                    match result {
                        Ok(report) => {
                            self.doctor_report = Some(report);
                            self.doctor_error = None;
                        }
                        Err(error) => {
                            self.doctor_report = None;
                            self.doctor_error = Some(error);
                        }
                    }
                }
                BgMessage::Connect { host, verb, result } => {
                    self.connect_inflight = false;
                    // Suppress notices for silent dry-runs if any are added later.
                    if verb != "dry-run" {
                        match result {
                            Ok(text) => {
                                self.notice_success(format!("{}: {text}", backend::host_label(host)))
                            }
                            Err(error) => {
                                self.notice_error(format!("{}: {error}", backend::host_label(host)))
                            }
                        }
                    }
                    self.refresh_hosts();
                }
                BgMessage::Migrate(result) => match result {
                    Ok(text) => {
                        self.notice_success(format!("Migração: {text}"));
                        self.reload_config();
                    }
                    Err(error) => self.notice_error(format!("Migração: {error}")),
                },
            }
        }
        let _ = ctx;
    }

    fn execute_confirm(&mut self, action: ConfirmAction) {
        match action {
            ConfirmAction::RemoveProvider(name) => {
                match save_model_edit(&self.config_path, ModelEdit::Remove { name: name.clone() })
                {
                    Ok(saved) => {
                        self.apply_saved_config(saved);
                        if self
                            .provider_form
                            .as_ref()
                            .is_some_and(|form| form.original.as_deref() == Some(name.as_str()))
                        {
                            self.provider_form = None;
                        }
                        self.provider_tests.remove(&name);
                        self.notice_success(format!("Provedor `{name}` removido."));
                    }
                    Err(error) => {
                        self.notice_error(format!("Não foi possível remover `{name}`: {error}"));
                    }
                }
            }
            ConfirmAction::RemoveCredential(name) => match self.env_store.remove(&name) {
                Ok(()) => {
                    self.stored_credentials = self.env_store.names().unwrap_or_default();
                    self.notice_success(format!("Credencial `{name}` removida."));
                }
                Err(error) => {
                    self.notice_error(format!("Não foi possível remover `{name}`: {error}"));
                }
            },
            ConfirmAction::ForgetMemory(index) => self.memory_forget(index),
            ConfirmAction::StopDaemon => {
                self.send_ipc("Parar daemon", IpcRequest::Shutdown);
                self.notice_info("Solicitação de parada do daemon enviada.");
            }
            ConfirmAction::ResetSession => {
                self.send_ipc("Resetar sessão", IpcRequest::ResetSession);
            }
            ConfirmAction::RestoreControlDefaults => {
                self.control_form = ControlForm::from_settings(&ControlSettings::default());
                self.notice_info(
                    "Padrões carregados no formulário. Revise os campos e clique em Salvar.",
                );
            }
            ConfirmAction::RevokeAllWindows => match self.window_auth_store().clear() {
                Ok(()) => {
                    self.refresh_windows();
                    self.notice_success("Todas as autorizações de captura de janela foram revogadas.");
                }
                Err(error) => {
                    self.notice_error(format!("Não foi possível revogar as autorizações: {error}"));
                }
            },
        }
    }

    fn confirm_dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.confirm.clone() else {
            return;
        };
        let mut decision: Option<bool> = None;
        egui::Window::new(&dialog.title)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(440.0);
                ui.label(&dialog.message);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        decision = Some(false);
                    }
                    let confirm = egui::Button::new(
                        RichText::new("Confirmar").strong().color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(170, 55, 55));
                    if ui.add(confirm).clicked() {
                        decision = Some(true);
                    }
                });
            });
        match decision {
            Some(true) => {
                self.confirm = None;
                self.execute_confirm(dialog.action);
            }
            Some(false) => self.confirm = None,
            None => {}
        }
    }
}

pub fn session_state_label(state: SessionState) -> &'static str {
    match state {
        SessionState::Ready => "Pronta",
        SessionState::Listening => "Ouvindo",
        SessionState::Running => "Executando",
        SessionState::Paused => "Pausada",
        SessionState::Editing => "Editando",
        SessionState::Reviewing => "Aguardando Confirm",
        SessionState::Terminated => "Encerrada",
    }
}

pub fn execution_mode_label(mode: ExecutionMode) -> &'static str {
    match mode {
        ExecutionMode::Standard => "Standard (padrão)",
        ExecutionMode::StepConfirm => "Confirmar tudo",
        ExecutionMode::DryRun => "Dry run (só plano)",
        ExecutionMode::Guide => "Guide (orientar)",
    }
}

pub fn pacing_label(pacing: ActionPacing) -> &'static str {
    match pacing {
        ActionPacing::Calm => "Calmo",
        ActionPacing::Standard => "Padrão",
        ActionPacing::Fast => "Rápido",
    }
}

pub fn hud_style_label(style: HudStyle) -> &'static str {
    match style {
        HudStyle::Companion => "Companion",
        HudStyle::Pill => "Pill",
        HudStyle::TrayOnly => "Só bandeja",
    }
}

pub fn hud_anchor_label(anchor: HudAnchor) -> &'static str {
    match anchor {
        HudAnchor::TopLeft => "Superior esquerdo",
        HudAnchor::TopRight => "Superior direito",
        HudAnchor::MiddleLeft => "Meio esquerdo",
        HudAnchor::MiddleRight => "Meio direito",
        HudAnchor::BottomLeft => "Inferior esquerdo",
        HudAnchor::BottomRight => "Inferior direito",
    }
}

pub fn locale_label(tag: &str) -> &'static str {
    match tag {
        "en" => "Inglês",
        "zh-CN" => "Chinês",
        "ja" => "Japonês",
        "ko" => "Coreano",
        "es" => "Espanhol",
        "pt-BR" => "Português (Brasil)",
        "ru" => "Russo",
        _ => "Idioma",
    }
}

pub fn provider_credential_summary(
    provider: &ProviderConfig,
    stored_credentials: &[String],
) -> String {
    let credential_name = provider.credential_name.as_deref();
    let api_key_env = provider.api_key_env.as_deref();
    let profile_env = provider.profile().credential_env().map(str::to_owned);
    let env_var = api_key_env.map(str::to_owned).or(profile_env.clone());
    if let Some(name) = credential_name {
        if std::env::var(name)
            .ok()
            .is_some_and(|value| !value.trim().is_empty())
        {
            return format!("env: {name}");
        }
        if stored_credentials.iter().any(|item| item == name) {
            return format!("cofre: {name}");
        }
        return format!("faltando: {name}");
    }
    if let Some(name) = env_var.as_deref() {
        let env_present = std::env::var(name)
            .ok()
            .is_some_and(|value| !value.trim().is_empty());
        let stored = stored_credentials.iter().any(|item| item == name);
        if env_present {
            return format!("env: {name}");
        }
        if stored {
            return format!("cofre: {name}");
        }
        if api_key_env.is_some() {
            return format!("faltando: {name}");
        }
        return "sem chave (keyless)".into();
    }
    "sem chave (keyless)".into()
}

pub fn save_control_and_apply(app: &mut RipcordApp) {
    let control = app.control_form.apply(&app.config.control);
    match save_control_settings(&app.config_path, &control) {
        Ok(saved) => {
            app.apply_saved_config(saved);
            if app.status.is_some() {
                app.send_ipc(
                    "Aplicar configurações",
                    IpcRequest::UpdateSettings(ripcord::daemon::RuntimeSettingsPatch {
                        mode: Some(app.config.control.execution_mode),
                        pacing: Some(app.config.control.pacing),
                        ..Default::default()
                    }),
                );
            }
            app.notice_success(
                "Configurações de controle salvas; modo e pacing aplicam ao daemon ativo.",
            );
        }
        Err(error) => app.notice_error(format!("Não foi possível salvar o controle: {error}")),
    }
}

pub fn save_ui_and_apply(app: &mut RipcordApp) {
    let ui = match app.ui_form.apply(&app.config.ui) {
        Ok(ui) => ui,
        Err(error) => {
            app.notice_error(error);
            return;
        }
    };
    match save_ui_settings(&app.config_path, &ui) {
        Ok(saved) => {
            app.apply_saved_config(saved);
            if app.status.is_some() {
                let locale = app
                    .config
                    .ui
                    .locale
                    .as_deref()
                    .and_then(ripcord::i18n::Locale::from_tag);
                app.send_ipc(
                    "Aplicar aparência",
                    IpcRequest::UpdateSettings(ripcord::daemon::RuntimeSettingsPatch {
                        skin: Some(app.config.ui.skin.clone()),
                        motion_trail: Some(app.config.ui.motion_trail),
                        locale,
                        hud_anchor: Some(app.config.ui.hud_anchor),
                        hud_style: Some(app.config.ui.hud_style),
                        ..Default::default()
                    }),
                );
            }
            app.notice_success("Aparência salva; HUD e idioma aplicam ao daemon ativo.");
        }
        Err(error) => app.notice_error(format!("Não foi possível salvar a aparência: {error}")),
    }
}

pub fn save_recording_and_apply(app: &mut RipcordApp) {
    let settings = app.recording_form.apply();
    match save_recording_settings(&app.config_path, &settings) {
        Ok(saved) => {
            app.apply_saved_config(saved);
            app.notice_success("Configurações de gravação salvas.");
        }
        Err(error) => app.notice_error(format!("Não foi possível salvar a gravação: {error}")),
    }
}

impl eframe::App for RipcordApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_messages(ctx);

        if !self.status_inflight && self.last_status_poll.elapsed() >= Duration::from_millis(1500)
        {
            self.poll_status_now();
        }
        let _ = self.bridge.is_running();
        if self.bridge_probe_at.elapsed() >= Duration::from_millis(2000) {
            self.bridge_port_open = backend::port_open(self.bridge.port);
            self.bridge_probe_at = Instant::now();
        }
        if self.page == Page::Doctor && !self.doctor_loaded_once && !self.doctor_loading {
            self.doctor_loading = true;
            backend::spawn_doctor(self.tx.clone(), self.config_arg.clone());
        }

        let mut top_action: Option<(&'static str, IpcRequest)> = None;
        egui::TopBottomPanel::top("ripcord_top").show(ctx, |ui| {
            ui.add_space(5.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Ripcord")
                        .heading()
                        .strong()
                        .color(ACCENT),
                );
                ui.separator();
                if self.status.is_some() {
                    ui.colored_label(GREEN, "•");
                    ui.label("Daemon: rodando");
                } else if self.daemon_error.is_some() {
                    ui.colored_label(RED, "•");
                    ui.label("Daemon: erro");
                } else {
                    ui.colored_label(MUTED, "•");
                    ui.label("Daemon: parado");
                }
                if let Some(status) = &self.status {
                    ui.separator();
                    ui.label(format!(
                        "Sessão: {}",
                        session_state_label(status.session.state)
                    ));
                    if let Some(route) = &status.active_route {
                        ui.separator();
                        ui.label(format!("Rota ativa: {route}"));
                    }
                    if status.permission_pending {
                        ui.colored_label(YELLOW, "Aguardando permissão");
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let stop = egui::Button::new(
                        RichText::new("STOP").strong().color(Color32::WHITE),
                    )
                    .fill(Color32::from_rgb(190, 48, 48));
                    if ui
                        .add(stop)
                        .on_hover_text("Parar a sessão imediatamente (session_stop)")
                        .clicked()
                    {
                        top_action = Some(("Parar sessão", IpcRequest::Stop));
                    }
                    let daemon_online = self.status.is_some();
                    let paused = self
                        .status
                        .as_ref()
                        .is_some_and(|status| status.session.state == SessionState::Paused);
                    if paused {
                        if ui
                            .add_enabled(daemon_online, egui::Button::new("Retomar"))
                            .clicked()
                        {
                            top_action = Some(("Retomar sessão", IpcRequest::Resume));
                        }
                    } else if ui
                        .add_enabled(daemon_online, egui::Button::new("Pausar"))
                        .clicked()
                    {
                        top_action = Some(("Pausar sessão", IpcRequest::Pause));
                    }
                    if ui.button("Atualizar").clicked() {
                        self.poll_status_now();
                    }
                });
            });
            ui.add_space(4.0);
        });
        if let Some((label, request)) = top_action {
            self.send_ipc(label, request);
        }

        let mut next_page = self.page;
        egui::SidePanel::left("ripcord_sidebar")
            .resizable(false)
            .exact_width(190.0)
            .show(ctx, |ui| {
                ui.add_space(8.0);
                for page in Page::ALL {
                    let selected = self.page == page;
                    let response = ui.add_sized(
                        [ui.available_width(), 28.0],
                        egui::Button::selectable(selected, page.label()),
                    );
                    if response.clicked() {
                        next_page = page;
                    }
                    if page == Page::Integrations && selected && !self.hosts_loaded {
                        // Loaded in the page body when first rendered.
                    }
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.add_space(10.0);
                    ui.small(format!("Config: {}", self.config_path.display()));
                    ui.small(format!("ripcord-app {}", env!("CARGO_PKG_VERSION")));
                });
            });
        self.page = next_page;

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(notice) = self.notice.clone() {
                let color = match notice.kind {
                    NoticeKind::Info => Color32::from_rgb(96, 148, 210),
                    NoticeKind::Success => GREEN,
                    NoticeKind::Error => RED,
                };
                let mut dismiss = false;
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.colored_label(color, match notice.kind {
                            NoticeKind::Info => "INFO",
                            NoticeKind::Success => "OK",
                            NoticeKind::Error => "ERRO",
                        });
                        ui.label(&notice.text);
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui.small_button("Fechar").clicked() {
                                    dismiss = true;
                                }
                            },
                        );
                    });
                });
                if dismiss {
                    self.notice = None;
                }
                ui.add_space(4.0);
            }
            if let Some(error) = self.config_error.clone() {
                ui.colored_label(
                    RED,
                    format!("Configuração inválida: {error} — corrija em Config. TOML ou recarregue."),
                );
                ui.add_space(4.0);
            }
            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| match self.page {
                    Page::Overview => self.page_overview(ui),
                    Page::Providers => self.page_providers(ui),
                    Page::Models => self.page_models(ui),
                    Page::Credentials => self.page_credentials(ui),
                    Page::Control => self.page_control(ui),
                    Page::VoiceHud => self.page_voice_hud(ui),
                    Page::Activity => self.page_activity(ui),
                    Page::Memory => self.page_memory(ui),
                    Page::Windows => self.page_windows(ui),
                    Page::Integrations => self.page_integrations(ui),
                    Page::Doctor => self.page_doctor(ui),
                    Page::Toml => self.page_toml(ui),
                });
        });

        self.confirm_dialog_ui(ctx);
        ctx.request_repaint_after(Duration::from_millis(400));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_aliases_cover_cli_and_agent_names() {
        assert_eq!(Page::from_arg("overview"), Some(Page::Overview));
        assert_eq!(Page::from_arg("models"), Some(Page::Models));
        assert_eq!(Page::from_arg("routes"), Some(Page::Models));
        assert_eq!(Page::from_arg("tasks"), Some(Page::Activity));
        assert_eq!(Page::from_arg("voice"), Some(Page::VoiceHud));
        assert_eq!(Page::from_arg("windows"), Some(Page::Windows));
        assert_eq!(Page::from_arg("janelas"), Some(Page::Windows));
        assert_eq!(Page::from_arg("integrations"), Some(Page::Integrations));
        assert_eq!(Page::from_arg("doctor"), Some(Page::Doctor));
        assert_eq!(Page::from_arg("toml"), Some(Page::Toml));
        assert_eq!(Page::from_arg("nao-existe"), None);
    }

    #[test]
    fn provider_form_trims_fields_and_validates_numbers() {
        let mut form = ProviderForm::new();
        assert!(form.build().unwrap_err().contains("nome"));
        form.name = " local ".into();
        form.kind = "openai-compat".into();
        form.endpoint = " http://127.0.0.1:8000/v1 ".into();
        form.model = " qwen ".into();
        form.credential_name = " work ".into();
        form.timeout_secs = "15".into();
        let (name, provider) = form.build().unwrap();
        assert_eq!(name, "local");
        assert_eq!(provider.endpoint.as_deref(), Some("http://127.0.0.1:8000/v1"));
        assert_eq!(provider.model.as_deref(), Some("qwen"));
        assert_eq!(provider.credential_name.as_deref(), Some("work"));
        assert_eq!(provider.timeout_secs, Some(15));
        assert!(provider.api_key_env.is_none());

        form.timeout_secs = "abc".into();
        assert!(form.build().unwrap_err().contains("timeout_secs"));
    }

    #[test]
    fn control_form_parses_wake_words_and_budget() {
        let base = ControlSettings::default();
        let mut form = ControlForm::from_settings(&base);
        form.wake_enabled = true;
        form.wake_words = " ei ripcord, , ripcord ".into();
        form.budget_enabled = true;
        form.budget_usd = 2.5;
        form.model_timeout_enabled = true;
        form.model_timeout_secs = 45;
        form.monitor_id = "  monitor-1  ".into();
        let control = form.apply(&base);
        assert!(control.wake_enabled);
        assert_eq!(control.wake_words, ["ei ripcord", "ripcord"]);
        assert_eq!(control.max_session_micro_usd, Some(2_500_000));
        assert_eq!(control.model_timeout_secs, Some(45));
        assert_eq!(control.monitor_id.as_deref(), Some("monitor-1"));
        form.budget_enabled = false;
        form.model_timeout_enabled = false;
        form.monitor_id.clear();
        let control = form.apply(&base);
        assert!(control.max_session_micro_usd.is_none());
        assert!(control.model_timeout_secs.is_none());
        assert!(control.monitor_id.is_none());
    }

    #[test]
    fn ui_form_rejects_invalid_skin_and_clamps_scale() {
        let base = UiSettings::default();
        let mut form = UiForm::from_settings(&base);
        form.skin = "bad skin".into();
        assert!(form.apply(&base).is_err());
        form.skin = "default".into();
        form.hud_scale_enabled = true;
        form.hud_scale = 9.0;
        form.locale = Some("pt-BR".into());
        let ui = form.apply(&base).unwrap();
        assert_eq!(ui.hud_scale, Some(3.0));
        assert_eq!(ui.locale.as_deref(), Some("pt-BR"));
        form.hud_scale_enabled = false;
        assert_eq!(form.apply(&base).unwrap().hud_scale, None);
    }

    #[test]
    fn credential_summary_distinguishes_keyless_missing_and_stored() {
        let local = ProviderConfig {
            kind: "ollama".into(),
            ..Default::default()
        };
        assert_eq!(provider_credential_summary(&local, &[]), "sem chave (keyless)");
        let missing = ProviderConfig {
            kind: "openai-compat".into(),
            api_key_env: Some("RIPCORD_APP_TEST_MISSING_KEY_XYZ".into()),
            ..Default::default()
        };
        assert!(provider_credential_summary(&missing, &[]).starts_with("faltando"));
        let stored = ProviderConfig {
            kind: "openai-compat".into(),
            credential_name: Some("work".into()),
            ..Default::default()
        };
        assert_eq!(
            provider_credential_summary(&stored, &["work".into()]),
            "cofre: work"
        );
    }
}
