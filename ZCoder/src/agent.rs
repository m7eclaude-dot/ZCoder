use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
};

#[derive(Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    pub text: String,
}
impl Message {
    pub fn new(role: &str, text: impl Into<String>) -> Self {
        Self {
            role: role.into(),
            text: text.into(),
        }
    }
}
#[derive(Clone, Deserialize)]
pub struct Plugin {
    pub name: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
}
pub fn plugins(root: &Path) -> Vec<Plugin> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(root.join(".zcoder/plugins")) {
        for entry in entries.flatten() {
            if entry.path().extension().and_then(|s| s.to_str()) == Some("json") {
                if let Ok(data) = fs::read_to_string(entry.path()) {
                    if let Ok(p) = serde_json::from_str::<Plugin>(&data) {
                        out.push(p);
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}
pub enum Event {
    Log(Message),
    Approval {
        description: String,
        reply: mpsc::Sender<bool>,
    },
    Done,
}
#[derive(Clone)]
pub struct Config {
    pub root: PathBuf,
    pub model: String,
    pub endpoint: String,
    pub api_key: Option<String>,
    pub plugins: Vec<Plugin>,
}
fn project_path(root: &Path, path: &str) -> Result<PathBuf, String> {
    let p = Path::new(path);
    if p.is_absolute()
        || p.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::Prefix(_)
            )
        })
    {
        return Err("Use a relative project path without ..".into());
    }
    let full = root.join(p);
    let mut existing = full.as_path();
    while !existing.exists() {
        existing = existing.parent().ok_or("Invalid path")?;
    }
    if !existing
        .canonicalize()
        .map_err(|e| e.to_string())?
        .starts_with(root.canonicalize().map_err(|e| e.to_string())?)
    {
        return Err("Path is outside the project".into());
    }
    Ok(full)
}
fn complete(cfg: &Config, history: &[Message], readonly: bool) -> Result<Value, String> {
    let instructions = if readonly {
        "You are a read-only coding subagent. Return exactly one JSON object: {\"action\":\"list\",\"path\":\"\"}, {\"action\":\"read\",\"path\":\"relative path\"}, or {\"action\":\"finish\",\"text\":\"answer\"}."
    } else {
        "You are ZCoder, a coding agent working in a local project. Return exactly one JSON object per turn, no markdown. Actions: {\"action\":\"list\",\"path\":\"\"}, {\"action\":\"read\",\"path\":\"relative path\"}, {\"action\":\"write\",\"path\":\"relative path\",\"text\":\"complete file contents\"}, {\"action\":\"run\",\"program\":\"cargo\",\"args\":[\"test\"]}, {\"action\":\"delegate\",\"tasks\":[\"independent read-only investigation\"]}, {\"action\":\"plugin\",\"name\":\"registered name\",\"input\":\"text\"}, {\"action\":\"finish\",\"text\":\"summary\"}. Inspect files before editing. Request only relevant actions. Writes and commands require user approval."
    };
    let mut messages = vec![
        json!({"role":"system","content":format!("{} Available plugins: {}. MCP servers: {}. To discover tools return {{\"action\":\"mcp\",\"server\":\"name\",\"tool\":\"list\",\"arguments\":{{}}}}. To call one use its tool name and arguments object.", instructions, cfg.plugins.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(", "), crate::mcp::servers(&cfg.root).keys().cloned().collect::<Vec<_>>().join(", "))}),
    ];
    for m in history {
        messages.push(
            json!({"role": if m.role == "user" { "user" } else { "assistant" }, "content":m.text}),
        );
    }
    let local_ollama = cfg.endpoint == "http://127.0.0.1:11434/v1";
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .build()
        .map_err(|e| e.to_string())?;
    let (url, body) = if local_ollama {
        (
            format!("{}/api/chat", cfg.endpoint.trim_end_matches("/v1")),
            json!({"model":cfg.model,"messages":messages,"format":"json","think":false,"stream":false,
                "options":{"temperature":0.2,"num_predict":4096}}),
        )
    } else {
        (
            format!("{}/chat/completions", cfg.endpoint.trim_end_matches('/')),
            json!({"model":cfg.model,"messages":messages,"response_format":{"type":"json_object"}}),
        )
    };
    let mut request = client.post(url).json(&body);
    if let Some(key) = &cfg.api_key {
        request = request.bearer_auth(key);
    }
    let res: Value = request
        .send()
        .map_err(|e| e.to_string())?
        .error_for_status()
        .map_err(|e| e.to_string())?
        .json()
        .map_err(|e| e.to_string())?;
    let content = (if local_ollama {
        &res["message"]["content"]
    } else {
        &res["choices"][0]["message"]["content"]
    })
    .as_str()
    .ok_or("Model returned no message")?;
    if content.trim().is_empty() {
        return Err(
            "The model returned an empty answer. Try Qwen or retry after the model loads.".into(),
        );
    }
    if let Ok(value) = serde_json::from_str::<Value>(content) {
        return Ok(value);
    }
    let trimmed = content
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        return Ok(value);
    }
    Ok(json!({"action":"finish","text":content}))
}
fn list(root: &Path, path: &str) -> Result<String, String> {
    let p = project_path(root, path)?;
    let entries = fs::read_dir(p).map_err(|e| e.to_string())?;
    let mut names = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), ".git" | "target" | "node_modules") {
            continue;
        }
        names.push(format!(
            "{}{}",
            name,
            if e.path().is_dir() { "/" } else { "" }
        ));
    }
    names.sort();
    Ok(names.join("\n"))
}
fn read(root: &Path, path: &str) -> Result<String, String> {
    let p = project_path(root, path)?;
    if fs::metadata(&p).map_err(|e| e.to_string())?.len() > 200_000 {
        return Err("File exceeds 200 KB read limit".into());
    }
    fs::read_to_string(p).map_err(|e| e.to_string())
}
fn ask(tx: &mpsc::Sender<Event>, description: String) -> bool {
    let (a, b) = mpsc::channel();
    tx.send(Event::Approval {
        description,
        reply: a,
    })
    .is_ok()
        && b.recv().unwrap_or(false)
}
fn subagent(cfg: Config, task: String) -> String {
    let mut h = vec![Message::new("user", task)];
    for _ in 0..12 {
        let v = match complete(&cfg, &h, true) {
            Ok(v) => v,
            Err(e) => return e,
        };
        let action = v["action"].as_str().unwrap_or("");
        let path = v["path"].as_str().unwrap_or("");
        if action == "finish" {
            return v["text"].as_str().unwrap_or("").into();
        }
        let result = match action {
            "read" => read(&cfg.root, path),
            "list" => list(&cfg.root, path),
            _ => Err("Unknown read-only action".into()),
        };
        h.push(Message::new("assistant", v.to_string()));
        h.push(Message::new(
            "user",
            format!("Tool result: {}", result.unwrap_or_else(|e| e)),
        ));
    }
    "Subagent reached its step limit.".into()
}
pub fn side_chat(cfg: Config, task: String) -> String {
    subagent(cfg, task)
}
fn execute(
    mut cfg: Config,
    mut history: Vec<Message>,
    tx: &mpsc::Sender<Event>,
) -> Result<(), String> {
    for _ in 0..24 {
        let v = match complete(&cfg, &history, false) {
            Err(e)
                if e.contains("empty answer")
                    && cfg.endpoint == "http://127.0.0.1:11434/v1"
                    && cfg.model.starts_with("deepseek-r1") =>
            {
                cfg.model = "qwen2.5-coder:1.5b".into();
                let _ = tx.send(Event::Log(Message::new(
                    "activity",
                    "DeepSeek returned an empty answer. Retrying with local Qwen.",
                )));
                complete(&cfg, &history, false)?
            }
            result => result?,
        };
        let action = v["action"].as_str().unwrap_or("");
        let path = v["path"].as_str().unwrap_or("");
        if action == "finish" {
            let _ = tx.send(Event::Log(Message::new(
                "assistant",
                v["text"].as_str().unwrap_or(""),
            )));
            return Ok(());
        }
        let result: Result<String, String> = match action {
            "list" => list(&cfg.root, path),
            "read" => read(&cfg.root, path),
            "mcp" => {
                let name = v["server"].as_str().unwrap_or("");
                let tool = v["tool"].as_str().unwrap_or("list");
                let servers = crate::mcp::servers(&cfg.root);
                if let Some(server) = servers.get(name) {
                    if ask(
                        tx,
                        format!(
                            "Connect to MCP server {name} and run {tool}\nArguments: {}",
                            v["arguments"]
                        ),
                    ) {
                        crate::mcp::call(
                            &cfg.root,
                            server,
                            tool,
                            v.get("arguments").cloned().unwrap_or_else(|| json!({})),
                        )
                    } else {
                        Err("User declined MCP action.".into())
                    }
                } else {
                    Err("MCP server is not configured.".into())
                }
            }
            "write" => {
                let full = project_path(&cfg.root, path)?;
                let content = v["text"].as_str().ok_or("Missing file content")?;
                if ask(tx, format!("Write file: {path}\n\n{content}")) {
                    if let Some(parent) = full.parent() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    fs::write(full, content)
                        .map_err(|e| e.to_string())
                        .map(|_| "File saved.".into())
                } else {
                    Err("User declined write.".into())
                }
            }
            "run" => {
                let program = v["program"].as_str().ok_or("Missing program")?;
                let args: Vec<&str> = v["args"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .collect();
                if ask(tx, format!("Run in project: {program} {}", args.join(" "))) {
                    let out = Command::new(program)
                        .args(&args)
                        .current_dir(&cfg.root)
                        .output()
                        .map_err(|e| e.to_string())?;
                    Ok(format!(
                        "Exit {}\n{}\n{}",
                        out.status,
                        String::from_utf8_lossy(&out.stdout),
                        String::from_utf8_lossy(&out.stderr)
                    )
                    .chars()
                    .take(30000)
                    .collect())
                } else {
                    Err("User declined command.".into())
                }
            }
            "delegate" => {
                let tasks: Vec<String> = v["tasks"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_str)
                    .take(4)
                    .map(str::to_owned)
                    .collect();
                let handles: Vec<_> = tasks
                    .into_iter()
                    .map(|task| {
                        let c = cfg.clone();
                        thread::spawn(move || {
                            let answer = subagent(c, task.clone());
                            format!("{task}: {answer}")
                        })
                    })
                    .collect();
                Ok(handles
                    .into_iter()
                    .filter_map(|h| h.join().ok())
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
            "plugin" => {
                let name = v["name"].as_str().unwrap_or("");
                let input = v["input"].as_str().unwrap_or("");
                if let Some(p) = cfg.plugins.iter().find(|p| p.name == name) {
                    if ask(
                        tx,
                        format!("Run plugin {} ({})\nInput: {input}", p.name, p.program),
                    ) {
                        let mut child = Command::new(&p.program)
                            .args(&p.args)
                            .current_dir(&cfg.root)
                            .stdin(Stdio::piped())
                            .stdout(Stdio::piped())
                            .stderr(Stdio::piped())
                            .spawn()
                            .map_err(|e| e.to_string())?;
                        if let Some(mut stdin) = child.stdin.take() {
                            let _ = stdin.write_all(input.as_bytes());
                        }
                        let out = child.wait_with_output().map_err(|e| e.to_string())?;
                        Ok(format!(
                            "Exit {}\n{}\n{}",
                            out.status,
                            String::from_utf8_lossy(&out.stdout),
                            String::from_utf8_lossy(&out.stderr)
                        )
                        .chars()
                        .take(30000)
                        .collect())
                    } else {
                        Err("User declined plugin.".into())
                    }
                } else {
                    Err("Plugin not registered.".into())
                }
            }
            _ => Err("Unknown action.".into()),
        };
        let result = result.unwrap_or_else(|e| format!("Error: {e}"));
        let _ = tx.send(Event::Log(Message::new(
            "activity",
            format!(
                "{action} {path}\n{}",
                result.chars().take(1000).collect::<String>()
            ),
        )));
        history.push(Message::new("assistant", v.to_string()));
        history.push(Message::new(
            "user",
            format!(
                "Tool result: {}",
                result.chars().take(30000).collect::<String>()
            ),
        ));
    }
    Err("Agent reached its step limit.".into())
}
pub fn start(cfg: Config, history: Vec<Message>, tx: mpsc::Sender<Event>) {
    thread::spawn(move || {
        let _ = tx.send(Event::Log(Message::new(
            "activity",
            format!("Connecting to {}…", cfg.model),
        )));
        if let Err(e) = execute(cfg, history, &tx) {
            let _ = tx.send(Event::Log(Message::new("error", e)));
        }
        let _ = tx.send(Event::Done);
    });
}
pub fn start_cli(
    root: PathBuf,
    program: String,
    args: Vec<String>,
    prompt: String,
    tx: mpsc::Sender<Event>,
) {
    thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            if !ask(&tx, format!("Run external agent {program} {} in {}. The agent may modify project files.\nTask: {prompt}", args.join(" "), root.display())) {
                return Err("External agent was declined.".into());
            }
            let uses_arg = args.iter().any(|a| a.contains("{prompt}"));
            let args: Vec<String> = args
                .iter()
                .map(|a| a.replace("{prompt}", &prompt))
                .collect();
            let mut child = Command::new(program)
                .args(args)
                .current_dir(root)
                .stdin(if uses_arg {
                    Stdio::null()
                } else {
                    Stdio::piped()
                })
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?;
            if let Some(mut input) = child.stdin.take() {
                input
                    .write_all(prompt.as_bytes())
                    .map_err(|e| e.to_string())?;
            }
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).into_owned());
            }
            Ok(String::from_utf8_lossy(&out.stdout).into_owned())
        })();
        let message = match result {
            Ok(s) => Message::new("assistant", s),
            Err(e) => Message::new("error", e),
        };
        let _ = tx.send(Event::Log(message));
        let _ = tx.send(Event::Done);
    });
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_parent_paths() {
        assert!(project_path(Path::new("."), "../outside").is_err());
    }
    #[test]
    fn plugin_manifest_defaults() {
        let p: Plugin = serde_json::from_str(r#"{"name":"demo","program":"echo"}"#).unwrap();
        assert!(p.args.is_empty());
    }
    #[test]
    fn agent_edits_only_after_approval() {
        use std::io::{BufRead, BufReader, Read};
        use std::net::TcpListener;
        let root = std::env::temp_dir().join(format!(
            "zcoder-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            for action in [
                json!({"action":"write","path":"hello.txt","text":"Hello"}),
                json!({"action":"finish","text":"Done"}),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':') {
                        if name.eq_ignore_ascii_case("content-length") {
                            length = value.trim().parse::<usize>().unwrap();
                        }
                    }
                }
                reader.read_exact(&mut vec![0; length]).unwrap();
                let body =
                    json!({"choices":[{"message":{"content":action.to_string()}}]}).to_string();
                write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
            }
        });
        let cfg = Config {
            root: root.clone(),
            model: "test".into(),
            endpoint,
            api_key: None,
            plugins: vec![],
        };
        let (tx, rx) = mpsc::channel();
        start(cfg, vec![Message::new("user", "Create hello")], tx);
        loop {
            match rx.recv_timeout(std::time::Duration::from_secs(15)).unwrap() {
                Event::Approval { reply, .. } => {
                    assert!(!root.join("hello.txt").exists());
                    reply.send(true).unwrap();
                }
                Event::Done => break,
                Event::Log(m) => assert_ne!(m.role, "error", "{}", m.text),
            }
        }
        server.join().unwrap();
        assert_eq!(fs::read_to_string(root.join("hello.txt")).unwrap(), "Hello");
        fs::remove_dir_all(root).unwrap();
    }
}
