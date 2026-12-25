use crate::agent::{self, Config, Event, Message};
use eframe::egui::{self, Color32, RichText, Ui};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
};

const BG: Color32 = Color32::from_rgb(23, 25, 27);
const PANEL: Color32 = Color32::from_rgb(32, 34, 36);
const LINE: Color32 = Color32::from_rgb(48, 51, 54);
const ACCENT: Color32 = Color32::from_rgb(137, 195, 155);
const MUTED: Color32 = Color32::from_rgb(155, 160, 163);
const TEXT: Color32 = Color32::from_rgb(239, 240, 241);
const OLLAMA: &str = "http://127.0.0.1:11434";
#[derive(Clone, Deserialize)]
struct ProviderPreset {
    id: String,
    name: String,
    endpoint: String,
}
#[derive(Clone, Copy, PartialEq)]
enum ProviderMode {
    Local,
    Api,
    Cli,
}
fn provider_catalog() -> Vec<ProviderPreset> {
    let mut entries: Vec<ProviderPreset> =
        serde_json::from_str(include_str!("../providers.json")).unwrap_or_default();
    for (id, name, endpoint) in [
        ("openai", "OpenAI", "https://api.openai.com/v1"),
        ("openrouter", "OpenRouter", "https://openrouter.ai/api/v1"),
        ("groq", "Groq", "https://api.groq.com/openai/v1"),
        (
            "gemini",
            "Google Gemini",
            "https://generativelanguage.googleapis.com/v1beta/openai",
        ),
    ] {
        if !entries.iter().any(|p| p.id == id) {
            entries.push(ProviderPreset {
                id: id.into(),
                name: name.into(),
                endpoint: endpoint.into(),
            });
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries
}

fn glass_button(ui: &mut Ui, text: &str) -> egui::Response {
    glass_button_style(ui, text, false)
}
fn glass_button_style(ui: &mut Ui, text: &str, primary: bool) -> egui::Response {
    let id = ui.make_persistent_id(("glass", text, primary));
    let font = egui::FontId::proportional(14.0);
    let galley = ui.painter().layout_no_wrap(
        text.to_owned(),
        font,
        if primary && ui.is_enabled() { BG } else { TEXT },
    );
    let size = egui::vec2(galley.size().x + 22.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover = ui
        .ctx()
        .animate_bool_with_time(id.with("hover"), response.hovered(), 0.14);
    let press = ui.ctx().animate_bool_with_time(
        id.with("press"),
        response.is_pointer_button_down_on(),
        0.08,
    );
    let painted = egui::Rect::from_center_size(rect.center(), rect.size() * (1.0 - 0.03 * press));
    if hover > 0.0 {
        ui.painter().rect_stroke(
            painted.expand(2.0),
            11.0,
            egui::Stroke::new(
                2.0_f32,
                Color32::from_rgba_unmultiplied(137, 195, 155, (35.0 * hover) as u8),
            ),
            egui::StrokeKind::Outside,
        );
    }
    let fill = if primary && response.enabled() {
        Color32::from_rgb(
            (137.0 + 10.0 * hover) as u8,
            (195.0 + 12.0 * hover) as u8,
            (155.0 + 10.0 * hover) as u8,
        )
    } else {
        Color32::from_rgb(
            (32.0 + 15.0 * hover) as u8,
            (34.0 + 18.0 * hover) as u8,
            (36.0 + 16.0 * hover) as u8,
        )
    };
    ui.painter().rect_filled(painted, 9.0, fill);
    ui.painter().rect_filled(
        egui::Rect::from_min_max(
            painted.min + egui::vec2(3.0, 2.0),
            egui::pos2(painted.max.x - 3.0, painted.min.y + 9.0),
        ),
        6.0,
        Color32::from_rgba_unmultiplied(210, 230, 220, (9.0 + 12.0 * hover) as u8),
    );
    ui.painter().rect_stroke(
        painted,
        9.0,
        egui::Stroke::new(
            1.0_f32,
            Color32::from_rgba_unmultiplied(155, 195, 171, (25.0 + 65.0 * hover) as u8),
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(
        painted.center() - galley.size() / 2.0,
        galley,
        if primary && response.enabled() {
            BG
        } else {
            TEXT
        },
    );
    response
}
const RECOMMENDED: &[&str] = &[
    "deepseek-r1:1.5b",
    "qwen2.5-coder:1.5b",
    "deepseek-r1:8b",
    "qwen2.5-coder:7b",
    "deepseek-coder-v2:16b",
];

enum ModelEvent {
    List(Result<Vec<String>, String>),
    Pulled(Result<String, String>),
}
fn start_portable_ollama() -> bool {
    if std::net::TcpStream::connect("127.0.0.1:11434").is_ok() {
        return false;
    }
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_owned))
    else {
        return false;
    };
    let Ok(location) = fs::read_to_string(dir.join("ollama-location.txt")) else {
        return false;
    };
    let exe = PathBuf::from(location.trim());
    if !exe.is_file() {
        return false;
    }
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("serve")
        .env("OLLAMA_HOST", "127.0.0.1:11434")
        .env("OLLAMA_NO_CLOUD", "1")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(models) = fs::read_to_string(dir.join("ollama-models.txt")).ok() {
        cmd.env("OLLAMA_MODELS", models.trim());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.spawn().is_ok()
}
fn model_request(tx: mpsc::Sender<ModelEvent>, pull: Option<String>) {
    std::thread::spawn(move || {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(3600))
            .build();
        if let Some(name) = pull {
            let result = (|| -> Result<String, String> {
                let res: serde_json::Value = client
                    .map_err(|e| e.to_string())?
                    .post(format!("{OLLAMA}/api/pull"))
                    .json(&serde_json::json!({"model":name,"stream":false}))
                    .send()
                    .map_err(|e| e.to_string())?
                    .error_for_status()
                    .map_err(|e| e.to_string())?
                    .json()
                    .map_err(|e| e.to_string())?;
                if res["status"] != "success" {
                    return Err(res.to_string());
                }
                Ok(name)
            })();
            let _ = tx.send(ModelEvent::Pulled(result));
        } else {
            let result = (|| -> Result<Vec<String>, String> {
                let client = client.map_err(|e| e.to_string())?;
                let mut response = client
                    .get(format!("{OLLAMA}/api/tags"))
                    .timeout(std::time::Duration::from_secs(4))
                    .send();
                for _ in 0..10 {
                    if response.is_ok() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    response = client
                        .get(format!("{OLLAMA}/api/tags"))
                        .timeout(std::time::Duration::from_secs(4))
                        .send();
                }
                let res: serde_json::Value = response
                    .map_err(|_| "Ollama is offline. Start Ollama and refresh.".to_owned())?
                    .error_for_status()
                    .map_err(|e| e.to_string())?
                    .json()
                    .map_err(|e| e.to_string())?;
                Ok(res["models"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|m| m["name"].as_str().map(str::to_owned))
                    .collect())
            })();
            let _ = tx.send(ModelEvent::List(result));
        }
    });
}

#[derive(Clone, Serialize, Deserialize)]
struct Session {
    title: String,
    messages: Vec<Message>,
}
impl Session {
    fn new() -> Self {
        Self {
            title: "New session".into(),
            messages: vec![],
        }
    }
}
#[derive(Default, PartialEq)]
enum Page {
    #[default]
    Workspace,
    Settings,
    Models,
    Intro,
    Sessions,
    Providers,
    Plugins,
}

fn intro_state_path() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("ZCoder/ui-state.txt")
}
fn write_intro_state(value: &str) {
    let path = intro_state_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, value);
}
fn show_intro_on_launch() -> bool {
    let state = fs::read_to_string(intro_state_path()).unwrap_or_default();
    state.trim() != "seen"
}
fn logo(ui: &mut Ui, size: f32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let p = ui.painter();
    let c = r.center();
    let s = size / 48.0;
    let point = |x: f32, y: f32| c + egui::vec2(x * s, y * s);
    let stroke = egui::Stroke::new(2.6 * s, ACCENT);
    p.rect_stroke(
        r.shrink(2.0 * s),
        13.0 * s,
        stroke,
        egui::StrokeKind::Inside,
    );
    p.add(egui::Shape::line(
        vec![
            point(-10.0, -9.0),
            point(10.0, -9.0),
            point(-10.0, 9.0),
            point(10.0, 9.0),
        ],
        stroke,
    ));
}

pub struct Workspace {
    root: PathBuf,
    sessions: Vec<Session>,
    active: usize,
    draft: String,
    model: String,
    model_rx: mpsc::Receiver<ModelEvent>,
    model_tx: mpsc::Sender<ModelEvent>,
    installed: Vec<String>,
    model_status: String,
    model_loading: bool,
    page: Page,
    rx: mpsc::Receiver<Event>,
    tx: mpsc::Sender<Event>,
    busy: bool,
    approval: Option<(String, mpsc::Sender<bool>)>,
    selected: Option<PathBuf>,
    preview: String,
    expanded: Vec<PathBuf>,
    sidebar_open: bool,
    inspector_open: bool,
    inspector_tab: usize,
    changes: String,
    side_draft: String,
    side_messages: Vec<String>,
    side_tx: mpsc::Sender<String>,
    side_rx: mpsc::Receiver<String>,
    terminal_draft: String,
    terminal_output: String,
    projects: Vec<PathBuf>,
    mcp_edit: Option<String>,
    mcp_status: String,
    provider_mode: ProviderMode,
    provider_name: String,
    api_endpoint: String,
    api_model: String,
    api_key: String,
    provider_search: String,
    cli_name: String,
    cli_program: String,
    cli_args: String,
}
impl Workspace {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        let mut style = (*cc.egui_ctx.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.override_text_color = Some(TEXT);
        style.visuals.panel_fill = BG;
        style.visuals.window_fill = PANEL;
        style.visuals.widgets.inactive.bg_fill = PANEL;
        style.visuals.widgets.hovered.bg_fill = LINE;
        style.visuals.selection.bg_fill = Color32::from_rgb(51, 76, 61);
        style.visuals.widgets.hovered.bg_stroke =
            egui::Stroke::new(1.0_f32, Color32::from_rgb(91, 128, 103));
        style.visuals.widgets.active.expansion = -0.45;
        style.spacing.item_spacing = egui::vec2(10.0, 9.0);
        cc.egui_ctx.set_style(style);
        let (tx, rx) = mpsc::channel();
        let (side_tx, side_rx) = mpsc::channel();
        let (model_tx, model_rx) = mpsc::channel();
        start_portable_ollama();
        model_request(model_tx.clone(), None);
        let projects: Vec<PathBuf> =
            fs::read_to_string(intro_state_path().with_file_name("projects.json"))
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
        let root = projects
            .first()
            .filter(|p| p.is_dir())
            .cloned()
            .unwrap_or_else(|| {
                std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(Path::to_owned))
                    .filter(|p| p.file_name().is_some_and(|n| n == "dist"))
                    .and_then(|p| p.parent().map(Path::to_owned))
                    .unwrap_or_else(|| {
                        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                    })
            });
        let mut app = Self {
            root,
            sessions: vec![],
            active: 0,
            draft: String::new(),
            model: "qwen2.5-coder:1.5b".into(),
            model_rx,
            model_tx,
            installed: vec![],
            model_status: "Connecting to Ollama…".into(),
            model_loading: true,
            page: if show_intro_on_launch() {
                Page::Intro
            } else {
                Page::Workspace
            },
            rx,
            tx,
            busy: false,
            approval: None,
            selected: None,
            preview: String::new(),
            expanded: vec![],
            sidebar_open: true,
            inspector_open: false,
            inspector_tab: 0,
            changes: String::new(),
            side_draft: String::new(),
            side_messages: vec![],
            side_tx,
            side_rx,
            terminal_draft: String::new(),
            terminal_output: String::new(),
            provider_mode: ProviderMode::Local,
            provider_name: String::new(),
            api_endpoint: String::new(),
            api_model: String::new(),
            api_key: String::new(),
            provider_search: String::new(),
            cli_name: String::new(),
            cli_program: String::new(),
            cli_args: String::new(),
            projects,
            mcp_edit: None,
            mcp_status: String::new(),
        };
        app.load();
        app
    }
    fn load(&mut self) {
        self.sessions = fs::read_to_string(self.root.join(".zcoder/sessions.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<Vec<Session>>(&s).ok())
            .unwrap_or_default();
        if self.sessions.is_empty() {
            self.sessions.push(Session::new());
        }
        self.active = 0;
        self.selected = None;
        self.preview.clear();
        self.expanded.clear();
    }
    fn save(&self) {
        if fs::create_dir_all(self.root.join(".zcoder")).is_ok() {
            if let Ok(s) = serde_json::to_string_pretty(&self.sessions) {
                let _ = fs::write(self.root.join(".zcoder/sessions.json"), s);
            }
        }
    }
    fn open_project(&mut self, path: PathBuf) {
        if self.busy {
            return;
        }
        self.save();
        self.root = path.clone();
        self.projects.retain(|p| p != &path);
        self.projects.insert(0, path);
        self.projects.truncate(30);
        let file = intro_state_path().with_file_name("projects.json");
        if let Some(parent) = file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(data) = serde_json::to_string(&self.projects) {
            let _ = fs::write(file, data);
        }
        self.load();
        self.mcp_edit = None;
        self.page = Page::Workspace;
    }
    fn send(&mut self) {
        let prompt = self.draft.trim().to_owned();
        if prompt.is_empty() || self.busy {
            return;
        }
        if prompt == "m7ekurdzaxo" {
            write_intro_state("reopen");
            self.draft.clear();
            let session = &mut self.sessions[self.active];
            session.messages.push(Message::new("user", prompt));
            session.messages.push(Message::new(
                "assistant",
                "Intro restored. Close and reopen ZCoder to see it on the next launch.",
            ));
            self.save();
            return;
        }
        if self.provider_mode == ProviderMode::Local
            && !self.installed.iter().any(|m| m == &self.model)
        {
            self.page = Page::Models;
            return;
        }
        if (self.provider_mode == ProviderMode::Api
            && (self.api_endpoint.trim().is_empty() || self.api_model.trim().is_empty()))
            || (self.provider_mode == ProviderMode::Cli && self.cli_program.trim().is_empty())
        {
            self.page = Page::Providers;
            return;
        }
        let session = &mut self.sessions[self.active];
        if session.messages.is_empty() {
            session.title = prompt.chars().take(30).collect();
        }
        session.messages.push(Message::new("user", prompt.clone()));
        self.draft.clear();
        let history = session
            .messages
            .iter()
            .filter(|m| m.role == "user" || m.role == "assistant")
            .cloned()
            .collect();
        self.busy = true;
        if self.provider_mode == ProviderMode::Cli {
            let args: Vec<String> = serde_json::from_str(&self.cli_args).unwrap_or_default();
            agent::start_cli(
                self.root.clone(),
                self.cli_program.clone(),
                args,
                prompt,
                self.tx.clone(),
            );
            self.save();
            return;
        }
        let cfg = Config {
            root: self.root.clone(),
            model: if self.provider_mode == ProviderMode::Api {
                self.api_model.clone()
            } else {
                self.model.clone()
            },
            endpoint: if self.provider_mode == ProviderMode::Api {
                self.api_endpoint.clone()
            } else {
                format!("{OLLAMA}/v1")
            },
            api_key: if self.provider_mode == ProviderMode::Api && !self.api_key.is_empty() {
                Some(self.api_key.clone())
            } else {
                None
            },
            plugins: agent::plugins(&self.root),
        };
        agent::start(cfg, history, self.tx.clone());
        self.save();
    }
    fn poll(&mut self) {
        while let Ok(text) = self.side_rx.try_recv() {
            if let Some(output) = text.strip_prefix("\0terminal:") {
                self.terminal_output = output.to_owned();
            } else {
                self.side_messages.push(text);
            }
        }
        while let Ok(event) = self.model_rx.try_recv() {
            match event {
                ModelEvent::List(Ok(models)) => {
                    self.installed = models;
                    self.model_loading = false;
                    self.model_status =
                        format!("Ollama online · {} installed", self.installed.len());
                    if !self.installed.iter().any(|m| m == &self.model) {
                        if let Some(first) = self.installed.first() {
                            self.model = first.clone();
                        }
                    }
                }
                ModelEvent::List(Err(e)) => {
                    self.model_loading = false;
                    self.installed.clear();
                    self.model_status = e;
                }
                ModelEvent::Pulled(result) => match result {
                    Ok(name) => {
                        self.model = name.clone();
                        self.installed.push(name);
                        self.refresh_models();
                    }
                    Err(e) => {
                        self.model_loading = false;
                        self.model_status = format!("Download failed: {e}");
                    }
                },
            }
        }
        while let Ok(e) = self.rx.try_recv() {
            match e {
                Event::Log(m) => self.sessions[self.active].messages.push(m),
                Event::Approval { description, reply } => {
                    self.approval = Some((description, reply))
                }
                Event::Done => {
                    self.busy = false;
                    self.save();
                }
            }
        }
    }
    fn refresh_models(&mut self) {
        self.model_loading = true;
        self.model_status = "Connecting to Ollama…".into();
        model_request(self.model_tx.clone(), None);
    }
    fn active_model(&self) -> &str {
        match self.provider_mode {
            ProviderMode::Local => &self.model,
            ProviderMode::Api => &self.api_model,
            ProviderMode::Cli => &self.cli_name,
        }
    }
    fn model_page(&self) -> Page {
        if self.provider_mode == ProviderMode::Local {
            Page::Models
        } else {
            Page::Providers
        }
    }
    fn intro(&mut self, ui: &mut Ui) {
        let h = ui.available_height();
        ui.add_space((h * 0.18).max(20.0));
        ui.vertical_centered(|ui| {
            logo(ui, 64.0);
            ui.add_space(22.0);
            ui.label(
                RichText::new("Welcome to ZCoder")
                    .size(34.0)
                    .strong()
                    .color(TEXT),
            );
            ui.add_space(8.0);
            ui.label(
                RichText::new("Your local coding workspace.")
                    .size(17.0)
                    .color(MUTED),
            );
            ui.add_space(24.0);
            ui.label(
                RichText::new("Local models  ·  Agent workflows  ·  Project plugins").color(MUTED),
            );
            ui.add_space(30.0);
            if glass_button_style(ui, "Open workspace", true).clicked() {
                write_intro_state("seen");
                self.page = Page::Workspace;
            }
        });
    }
    fn home(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        ui.horizontal(|ui| {
            logo(ui, 30.0);
            ui.label(RichText::new("ZCoder").size(18.0).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if glass_button(ui, "Models").clicked() {
                    self.page = Page::Models;
                }
                if glass_button(ui, "Providers").clicked() {
                    self.page = Page::Providers;
                }
                if glass_button(ui, "Plugins").clicked() {
                    self.page = Page::Plugins;
                }
                if glass_button(ui, "Sessions").clicked() {
                    self.page = Page::Sessions;
                }
            });
        });
        let width = (rect.width() - 36.0).min(740.0);
        let area = egui::Rect::from_min_max(
            egui::pos2(rect.center().x - width / 2.0, ui.cursor().top()),
            rect.max,
        );
        let area = egui::Rect::from_min_max(area.min, egui::pos2(area.min.x + width, area.max.y));
        ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
            ui.add_space((area.height() * 0.20).max(12.0));
            ui.vertical_centered(|ui| {
                logo(ui, 50.0);
                ui.add_space(18.0);
                ui.label(
                    RichText::new("What should we build in ZCoder?")
                        .size(28.0)
                        .color(TEXT),
                );
            });
            ui.add_space((ui.available_height() - 172.0).max(12.0));
            egui::Frame::new()
                .fill(PANEL)
                .corner_radius(14)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("This computer").size(13.0).color(MUTED));
                        ui.separator();
                        if ui
                            .button(self.root.file_name().unwrap_or_default().to_string_lossy())
                            .clicked()
                        {
                            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                self.open_project(p);
                            }
                        }
                        if glass_button(ui, "Open project").clicked() {
                            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                self.open_project(p);
                            }
                        }
                    });
                });
            let mut send = false;
            egui::Frame::new()
                .fill(LINE)
                .corner_radius(18)
                .inner_margin(14)
                .show(ui, |ui| {
                    let response = ui.add(
                        egui::TextEdit::multiline(&mut self.draft)
                            .frame(false)
                            .hint_text("Describe a task…")
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    );
                    if response.has_focus()
                        && ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter))
                    {
                        send = true;
                    }
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(if self.provider_mode == ProviderMode::Local {
                                "Local agent"
                            } else {
                                "Connected agent"
                            })
                            .size(12.0)
                            .color(ACCENT),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if glass_button_style(ui, "Send", true).clicked() {
                                send = true;
                            }
                            if glass_button(ui, self.active_model()).clicked() {
                                self.page = self.model_page();
                            }
                        });
                    });
                });
            if send {
                self.send();
            }
        });
    }
    fn sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            logo(ui, 34.0);
            ui.label(RichText::new("ZCoder").size(22.0).strong().color(TEXT));
        });
        ui.add_space(20.0);
        ui.separator();
        ui.add_space(8.0);
        if glass_button(ui, "New chat").clicked() && !self.busy {
            self.sessions.insert(0, Session::new());
            self.active = 0;
            self.page = Page::Workspace;
            self.save();
        }
        if glass_button(ui, "Library").clicked() {
            self.page = Page::Sessions;
        }
        if glass_button(ui, "Changes").clicked() {
            self.page = Page::Workspace;
            self.inspector_open = true;
            self.inspector_tab = 1;
        }
        ui.add_space(12.0);
        ui.label(RichText::new("WORKSPACE").size(11.0).strong().color(MUTED));
        if ui
            .add_enabled(!self.busy, egui::Button::new("Open project…").fill(PANEL))
            .clicked()
        {
            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                self.open_project(p);
            }
        }
        ui.label(RichText::new("Projects").size(13.0).color(MUTED));
        for p in self.projects.clone() {
            if ui
                .add_enabled(
                    !self.busy,
                    egui::Button::new(p.file_name().unwrap_or_default().to_string_lossy())
                        .selected(p == self.root),
                )
                .clicked()
            {
                self.open_project(p);
            }
        }
        ui.label(
            RichText::new(self.root.file_name().unwrap_or_default().to_string_lossy())
                .color(ACCENT)
                .strong(),
        );
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("SESSIONS").size(11.0).strong().color(MUTED));
            if ui
                .add_enabled(!self.busy, egui::Button::new("+").small())
                .clicked()
            {
                self.sessions.insert(0, Session::new());
                self.active = 0;
                self.page = Page::Workspace;
                self.save();
            }
        });
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for i in 0..self.sessions.len() {
                    let title = self.sessions[i].title.clone();
                    if ui
                        .add_enabled(
                            !self.busy,
                            egui::Button::new(title)
                                .selected(self.active == i && self.page == Page::Workspace),
                        )
                        .clicked()
                    {
                        self.active = i;
                        self.page = Page::Workspace;
                    }
                }
            });
        ui.add_space(12.0);
        ui.separator();
        if ui
            .selectable_label(self.page == Page::Workspace, "Workspace")
            .clicked()
        {
            self.page = Page::Workspace;
        }
        if ui
            .selectable_label(self.page == Page::Plugins, "Plugins")
            .clicked()
        {
            self.page = Page::Plugins;
        }
        if ui
            .selectable_label(self.page == Page::Models, "Models · Ollama")
            .clicked()
        {
            self.page = Page::Models;
        }
        if ui
            .selectable_label(self.page == Page::Settings, "Settings")
            .clicked()
        {
            self.page = Page::Settings;
        }
        if glass_button(ui, "Providers & agents").clicked() {
            self.page = Page::Providers;
        }
        if glass_button(ui, "Export project ZIP").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .set_file_name("project.zip")
                .save_file()
            {
                let root = self.root.clone();
                let tx = self.side_tx.clone();
                std::thread::spawn(move || {
                    let result = std::process::Command::new("tar.exe")
                        .args(["-a", "-c", "-f"])
                        .arg(&path)
                        .arg("--exclude=.git")
                        .arg("--exclude=target")
                        .arg("--exclude=.zcoder")
                        .arg("-C")
                        .arg(&root)
                        .arg(".")
                        .output();
                    let _ = tx.send(match result {
                        Ok(o) if o.status.success() => {
                            format!("ZIP exported to {}", path.display())
                        }
                        Ok(o) => format!("ZIP failed: {}", String::from_utf8_lossy(&o.stderr)),
                        Err(e) => format!("ZIP failed: {e}"),
                    });
                });
                self.inspector_open = true;
                self.inspector_tab = 2;
            }
        }
    }
    fn workspace(&mut self, ui: &mut Ui) {
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(&self.sessions[self.active].title)
                    .size(23.0)
                    .strong()
                    .color(TEXT),
            );
            ui.label(
                RichText::new(if self.busy { "Running" } else { "Ready" })
                    .size(12.0)
                    .color(ACCENT),
            );
        });
        ui.separator();
        let height = (ui.available_height() - 160.0).max(90.0);
        egui::ScrollArea::vertical()
            .stick_to_bottom(true)
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if self.sessions[self.active].messages.is_empty() {
                    ui.add_space(36.0);
                    ui.label(
                        RichText::new("Build with ZCoder")
                            .size(30.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.label(
                        RichText::new(
                            "Describe a change, investigate your project, or ask for a plan.",
                        )
                        .color(MUTED),
                    );
                    ui.add_space(18.0);
                    for prompt in [
                        "Explain this project’s architecture",
                        "Find a good first improvement",
                        "Plan a new feature",
                    ] {
                        if ui.add(egui::Button::new(prompt).fill(PANEL)).clicked() {
                            self.draft = prompt.into();
                        }
                    }
                }
                for m in &self.sessions[self.active].messages {
                    ui.add_space(10.0);
                    let (label, color) = match m.role.as_str() {
                        "user" => ("YOU", ACCENT),
                        "activity" => ("TOOL ACTIVITY", MUTED),
                        "error" => ("ERROR", Color32::LIGHT_RED),
                        _ => ("ZCODER", ACCENT),
                    };
                    ui.label(RichText::new(label).size(11.0).strong().color(color));
                    ui.add(egui::Label::new(RichText::new(&m.text).color(TEXT)).wrap());
                    ui.separator();
                }
                if self.busy {
                    ui.label(RichText::new("Agent working…").color(MUTED));
                }
            });
        ui.separator();
        let response = ui.add(
            egui::TextEdit::multiline(&mut self.draft)
                .hint_text("Describe a task for ZCoder…")
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        ui.horizontal(|ui| {
            if glass_button(ui, &format!("{} · Change model", self.active_model())).clicked() {
                self.page = self.model_page();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled_ui(!self.busy && !self.draft.trim().is_empty(), |ui| {
                        glass_button_style(ui, "Send", true)
                    })
                    .inner
                    .clicked()
                    || (response.has_focus()
                        && ui.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Enter)))
                {
                    self.send();
                }
                ui.label(RichText::new("Ctrl + Enter").size(11.0).color(MUTED));
            });
        });
    }
    fn tree(&mut self, ui: &mut Ui, dir: &Path, depth: usize) {
        if depth > 5 {
            return;
        }
        let mut entries: Vec<_> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort_by_key(|p| {
            (
                !p.is_dir(),
                p.file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase(),
            )
        });
        for p in entries.into_iter().take(200) {
            let name = p
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            if matches!(
                name.as_str(),
                ".git" | "target" | "node_modules" | ".zcoder"
            ) {
                continue;
            }
            let is_dir = p.is_dir();
            let open = self.expanded.contains(&p);
            let label = format!(
                "{}{}{}",
                "  ".repeat(depth),
                if is_dir {
                    if open {
                        "▾ "
                    } else {
                        "▸ "
                    }
                } else {
                    "  "
                },
                name
            );
            if ui
                .selectable_label(self.selected.as_ref() == Some(&p), label)
                .clicked()
            {
                if is_dir {
                    if open {
                        self.expanded.retain(|x| x != &p);
                    } else {
                        self.expanded.push(p.clone());
                    }
                } else {
                    self.preview = fs::metadata(&p)
                        .ok()
                        .filter(|m| m.len() <= 200000)
                        .and_then(|_| fs::read_to_string(&p).ok())
                        .unwrap_or_else(|| "Preview unavailable for this file.".into());
                    self.selected = Some(p.clone());
                }
            }
            if is_dir && open {
                self.tree(ui, &p, depth + 1);
            }
        }
    }
    fn inspector(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            for (i, title) in ["Files", "Changes", "Side chat", "Terminal", "Figma"]
                .iter()
                .enumerate()
            {
                if glass_button(ui, title).clicked() {
                    self.inspector_tab = i;
                }
            }
        });
        ui.separator();
        match self.inspector_tab {
            1 => {
                ui.heading("Changes");
                if glass_button(ui, "Refresh diff").clicked() {
                    self.changes = std::process::Command::new("git")
                        .args(["diff", "--"])
                        .current_dir(&self.root)
                        .output()
                        .map(|o| {
                            format!(
                                "{}{}",
                                String::from_utf8_lossy(&o.stdout),
                                String::from_utf8_lossy(&o.stderr)
                            )
                        })
                        .unwrap_or_else(|e| e.to_string());
                }
                egui::ScrollArea::both().show(ui, |ui| {
                    ui.monospace(if self.changes.is_empty() {
                        "No diff loaded."
                    } else {
                        &self.changes
                    });
                });
                return;
            }
            2 => {
                ui.heading("Side chat");
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        for message in &self.side_messages {
                            ui.label(message);
                            ui.separator();
                        }
                    });
                ui.text_edit_multiline(&mut self.side_draft);
                if glass_button(ui, "Send").clicked() && !self.side_draft.trim().is_empty() {
                    let task = std::mem::take(&mut self.side_draft);
                    self.side_messages.push(format!("You: {task}"));
                    let cfg = Config {
                        root: self.root.clone(),
                        model: self.model.clone(),
                        endpoint: format!("{OLLAMA}/v1"),
                        api_key: None,
                        plugins: agent::plugins(&self.root),
                    };
                    let tx = self.side_tx.clone();
                    std::thread::spawn(move || {
                        let _ = tx.send(agent::side_chat(cfg, task));
                    });
                }
                return;
            }
            3 => {
                ui.heading("Terminal");
                ui.label("Run a PowerShell command in the project.");
                ui.text_edit_singleline(&mut self.terminal_draft);
                if glass_button(ui, "Run").clicked() && !self.terminal_draft.trim().is_empty() {
                    let command = std::mem::take(&mut self.terminal_draft);
                    let root = self.root.clone();
                    let tx = self.side_tx.clone();
                    self.terminal_output = "Running…".into();
                    std::thread::spawn(move || {
                        let result = match std::process::Command::new("powershell")
                            .args(["-NoProfile", "-Command", &command])
                            .current_dir(root)
                            .output()
                        {
                            Ok(o) => format!(
                                "{}\n{}",
                                String::from_utf8_lossy(&o.stdout),
                                String::from_utf8_lossy(&o.stderr)
                            ),
                            Err(e) => e.to_string(),
                        };
                        let _ = tx.send(format!("\0terminal:{result}"));
                    });
                }
                egui::ScrollArea::both().show(ui, |ui| {
                    ui.monospace(&self.terminal_output);
                });
                return;
            }
            4 => {
                ui.heading("Figma");
                ui.label("ZCoder Desktop · design file");
                if glass_button(ui, "Copy design link").clicked() {
                    ui.ctx()
                        .copy_text("https://www.figma.com/design/CO665VAUsYgkRj5rSRjHLV".into());
                }
                return;
            }
            _ => {}
        }
        ui.add_space(14.0);
        ui.label(
            RichText::new("Project files")
                .size(17.0)
                .strong()
                .color(TEXT),
        );
        ui.separator();
        let root = self.root.clone();
        egui::ScrollArea::vertical()
            .max_height(ui.available_height() * 0.48)
            .show(ui, |ui| self.tree(ui, &root, 0));
        ui.separator();
        ui.label(
            RichText::new("File preview")
                .size(16.0)
                .strong()
                .color(TEXT),
        );
        if let Some(p) = &self.selected {
            ui.label(
                RichText::new(
                    p.strip_prefix(&self.root)
                        .unwrap_or(p)
                        .display()
                        .to_string(),
                )
                .size(11.0)
                .color(MUTED),
            );
            egui::ScrollArea::both().show(ui, |ui| {
                ui.label(
                    RichText::new(&self.preview)
                        .monospace()
                        .size(12.0)
                        .color(TEXT),
                );
            });
        } else {
            ui.label(RichText::new("Select a file to preview it.").color(MUTED));
        }
    }
}
impl eframe::App for Workspace {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        if self.page == Page::Intro {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(BG).inner_margin(20))
                .show(ctx, |ui| {
                    if self.page == Page::Intro {
                        self.intro(ui);
                    } else {
                        self.home(ui);
                    }
                });
            if self.model_loading {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            }
            return;
        }
        if self.sidebar_open {
            egui::SidePanel::left("navigation")
                .exact_width(210.0)
                .resizable(false)
                .frame(egui::Frame::new().fill(PANEL).inner_margin(16))
                .show(ctx, |ui| self.sidebar(ui));
        }
        if self.page == Page::Workspace && self.inspector_open {
            egui::SidePanel::right("inspector")
                .exact_width(270.0)
                .frame(egui::Frame::new().fill(PANEL).inner_margin(14))
                .show(ctx, |ui| self.inspector(ui));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(20))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if glass_button(ui, if self.sidebar_open { "Hide sidebar" } else { "Show sidebar" }).clicked() {
                        self.sidebar_open = !self.sidebar_open;
                    }
                    if glass_button(ui, if self.inspector_open { "Close panel" } else { "Open panel" }).clicked() {
                        self.inspector_open = !self.inspector_open;
                    }
                    ui.label(RichText::new("ZCoder workspace").color(MUTED));
                });
                ui.separator();
                match self.page {
                Page::Workspace if !self.busy && self.sessions[self.active].messages.is_empty() => self.home(ui),
                Page::Workspace => self.workspace(ui),
                Page::Intro => self.intro(ui),
                Page::Sessions => {
                    ui.label(RichText::new("Sessions").size(26.0).strong().color(TEXT));
                    ui.separator();
                    if ui.add_enabled(!self.busy, egui::Button::new("New session").fill(ACCENT)).clicked() {
                        self.sessions.insert(0, Session::new()); self.active = 0;
                        self.page = Page::Workspace; Workspace::save(self);
                    }
                    for i in 0..self.sessions.len() {
                        if ui.add_enabled(!self.busy, egui::Button::new(&self.sessions[i].title)).clicked() {
                            self.active = i; self.page = Page::Workspace;
                        }
                    }
                }
                Page::Models => {
                    ui.label(RichText::new("Local models").size(28.0).strong().color(TEXT));
                    ui.label(RichText::new("Run coding agents through your local Ollama server. No API key required.").color(MUTED));
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&self.model_status).color(ACCENT));
                        if ui.add_enabled(!self.model_loading, egui::Button::new("Refresh")).clicked() {
                            self.refresh_models();
                        }
                    });
                    ui.add_space(12.0);
                    ui.label(RichText::new("Installed").strong());
                    if self.installed.is_empty() { ui.label(RichText::new("No models detected. Start Ollama or download a model below.").color(MUTED)); }
                    for name in &self.installed {
                        if ui.selectable_label(self.model == *name, name).clicked() && !self.busy {
                            self.model = name.clone();
                            self.provider_mode = ProviderMode::Local;
                        }
                    }
                    ui.add_space(12.0);
                    ui.label(RichText::new("Recommended downloads").strong());
                    for &name in RECOMMENDED {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(name).monospace());
                            if self.installed.iter().any(|m| m == name) {
                                ui.label(RichText::new("Installed").color(MUTED));
                            } else if ui.add_enabled(!self.model_loading && !self.busy, egui::Button::new("Download")).clicked() {
                                self.model_loading = true;
                                self.model_status = format!("Downloading {name}…");
                                model_request(self.model_tx.clone(), Some(name.into()));
                            }
                        });
                    }
                    ui.label(RichText::new("Downloads can require several GB of disk space. Install and start Ollama first.").color(MUTED));
                    if glass_button(ui, "Back to workspace").clicked() { self.page = Page::Workspace; }
                }
                Page::Providers => {
                    ui.heading("Providers & agents");
                    ui.label(RichText::new("Local Ollama remains available without a key. API and CLI connections are optional.").color(MUTED));
                    ui.horizontal(|ui| {
                        if glass_button(ui, "Local Ollama").clicked() { self.provider_mode = ProviderMode::Local; }
                        if glass_button(ui, "API provider").clicked() { self.provider_mode = ProviderMode::Api; }
                        if glass_button(ui, "Agent CLI").clicked() { self.provider_mode = ProviderMode::Cli; }
                    });
                    ui.separator();
                    match self.provider_mode {
                        ProviderMode::Local => { ui.label("Active · Ollama"); }
                        ProviderMode::Api => {
                            let catalog = provider_catalog();
                            ui.label(format!("OpenAI-compatible catalog · {} presets", catalog.len()));
                            ui.text_edit_singleline(&mut self.provider_search).on_hover_text("Search providers");
                            egui::ComboBox::from_id_salt("provider-picker")
                                .selected_text(if self.provider_name.is_empty() { "Choose provider" } else { &self.provider_name })
                                .show_ui(ui, |ui| {
                                    for p in catalog.iter().filter(|p| p.name.to_lowercase().contains(&self.provider_search.to_lowercase())) {
                                        if ui.selectable_label(self.provider_name == p.name, &p.name).clicked() {
                                            self.provider_name = p.name.clone(); self.api_endpoint = p.endpoint.clone();
                                        }
                                    }
                                });
                            ui.label("API base URL"); ui.text_edit_singleline(&mut self.api_endpoint);
                            ui.label("Model ID"); ui.text_edit_singleline(&mut self.api_model);
                            ui.label("API key"); ui.add(egui::TextEdit::singleline(&mut self.api_key).password(true));
                            ui.label(RichText::new("Keys stay in memory for this session. Provider compatibility varies.").color(MUTED));
                        }
                        ProviderMode::Cli => {
                            ui.horizontal_wrapped(|ui| {
                                for (name, program, args) in [
                                    ("Codex", "codex", r#"["exec","-"]"#),
                                    ("Claude Code", "claude", r#"["-p"]"#),
                                    ("Cursor", "agent", r#"["-p","{prompt}"]"#),
                                    ("Antigravity", "agy", r#"["-p","{prompt}"]"#),
                                ] {
                                    if glass_button(ui, name).clicked() {
                                        self.cli_name=name.into(); self.cli_program=program.into(); self.cli_args=args.into();
                                    }
                                }
                            });
                            ui.label(format!("Selected: {}", self.cli_name));
                            ui.label("Executable"); ui.text_edit_singleline(&mut self.cli_program);
                            ui.label("Arguments as JSON array · {prompt} is replaced with the task; otherwise stdin is used.");
                            ui.text_edit_singleline(&mut self.cli_args);
                            ui.label(RichText::new("Install and sign in to the CLI separately. Each run requires approval.").color(MUTED));
                        }
                    }
                    if glass_button(ui, "Back to workspace").clicked() { self.page = Page::Workspace; }
                }
                Page::Settings => {
                    ui.label(
                        RichText::new("Agent settings")
                            .size(25.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.separator();
                    ui.label("Provider: Local Ollama");
                    ui.label(RichText::new(OLLAMA).monospace().color(ACCENT));
                    ui.label(RichText::new("No API keys or cloud accounts required.").color(MUTED));
                    if glass_button(ui, "Manage models").clicked() { self.page = Page::Models; }
                    if glass_button(ui, "Providers & agents").clicked() { self.page = Page::Providers; }
                    if glass_button(ui, "Back to workspace").clicked() {
                        self.page = Page::Workspace;
                    }
                }
                Page::Plugins => {
                    ui.label(
                        RichText::new("Project plugins")
                            .size(25.0)
                            .strong()
                            .color(TEXT),
                    );
                    ui.separator();
                    ui.label("Place JSON manifests in .zcoder/plugins in your project.");
                    ui.label(
                        RichText::new(r#"{"name":"example","program":"my-tool","args":[]}"#)
                            .monospace()
                            .color(ACCENT),
                    );
                    let plugins = agent::plugins(&self.root);
                    if plugins.is_empty() {
                        ui.label(RichText::new("No plugins registered.").color(MUTED));
                    }
                    for p in plugins {
                        ui.label(format!("{}  ·  {}", p.name, p.program));
                    }
                    ui.label(
                        RichText::new("The agent asks for approval before running a plugin.")
                            .color(MUTED),
                    );
                    ui.separator();
                    ui.heading("MCP servers");
                    let servers = crate::mcp::servers(&self.root);
                    for name in servers.keys() { ui.label(name); }
                    if servers.is_empty() { ui.label(RichText::new("No MCP servers configured.").color(MUTED)); }
                    if glass_button(ui, "Edit MCP config").clicked() {
                        self.mcp_edit = Some(fs::read_to_string(self.root.join(".zcoder/mcp.json"))
                            .unwrap_or_else(|_| "{\n  \"mcpServers\": {}\n}".into()));
                    }
                    if let Some(edit) = &mut self.mcp_edit {
                        ui.add(egui::TextEdit::multiline(edit).font(egui::TextStyle::Monospace).desired_rows(8));
                        if glass_button(ui, "Save MCP config").clicked() {
                            self.mcp_status = if serde_json::from_str::<serde_json::Value>(edit).is_err() {
                                "Invalid JSON.".into()
                            } else {
                                let dir = self.root.join(".zcoder");
                                match fs::create_dir_all(&dir).and_then(|_| fs::write(dir.join("mcp.json"), edit.as_bytes())) {
                                    Ok(()) => "MCP configuration saved.".into(),
                                    Err(e) => e.to_string(),
                                }
                            };
                        }
                        ui.label(&self.mcp_status);
                    }
                    if glass_button(ui, "Back to workspace").clicked() {
                        self.page = Page::Workspace;
                    }
                }
            }});
        if let Some((description, _)) = &self.approval {
            let mut decision = None;
            egui::Window::new("Approve agent action")
                .collapsible(false)
                .resizable(true)
                .show(ctx, |ui| {
                    ui.label("Review this action before continuing.");
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(description).monospace());
                        });
                    ui.horizontal(|ui| {
                        if glass_button(ui, "Decline").clicked() {
                            decision = Some(false);
                        }
                        if glass_button_style(ui, "Approve", true).clicked() {
                            decision = Some(true);
                        }
                    });
                });
            if let Some(d) = decision {
                if let Some((_, tx)) = self.approval.take() {
                    let _ = tx.send(d);
                }
            }
        }
        if self.busy
            || self.model_loading
            || (self.inspector_open && matches!(self.inspector_tab, 2 | 3))
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}
