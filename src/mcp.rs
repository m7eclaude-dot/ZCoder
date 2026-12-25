use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
};

#[derive(Clone, Deserialize)]
pub struct Server {
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
}
#[derive(Deserialize, Default)]
struct Settings {
    #[serde(default, rename = "mcpServers")]
    servers: BTreeMap<String, Server>,
}
pub fn servers(root: &Path) -> BTreeMap<String, Server> {
    std::fs::read_to_string(root.join(".zcoder/mcp.json"))
        .ok()
        .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .unwrap_or_default()
        .servers
}
pub fn call(root: &Path, server: &Server, tool: &str, args: Value) -> Result<String, String> {
    let mut child = Command::new(&server.command)
        .args(&server.args)
        .current_dir(root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let result = (|| -> Result<String, String> {
        let mut input = child.stdin.take().ok_or("Missing MCP stdin")?;
        let mut output = BufReader::new(child.stdout.take().ok_or("Missing MCP stdout")?);
        let send = |input: &mut std::process::ChildStdin, v: Value| -> Result<(), String> {
            writeln!(input, "{}", v)
                .and_then(|_| input.flush())
                .map_err(|e| e.to_string())
        };
        let receive =
            |output: &mut BufReader<std::process::ChildStdout>, id: i64| -> Result<Value, String> {
                loop {
                    let mut line = String::new();
                    if output.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                        return Err("MCP server closed its output".into());
                    }
                    let v: Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
                    if v["id"] == id {
                        if let Some(err) = v.get("error") {
                            return Err(err.to_string());
                        }
                        return Ok(v["result"].clone());
                    }
                }
            };
        send(
            &mut input,
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"ZCoder","version":"0.1.0"}}}),
        )?;
        receive(&mut output, 1)?;
        send(
            &mut input,
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        )?;
        let request = if tool == "list" {
            json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}})
        } else {
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":tool,"arguments":args}})
        };
        send(&mut input, request)?;
        Ok(receive(&mut output, 2)?.to_string())
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}
