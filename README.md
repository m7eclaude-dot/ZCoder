# ZCoder

A native Rust desktop workspace for working with AI coding agents. Open a project, describe a task, and review proposed file changes and commands in the desktop interface.

## Features

- Project browser, file previews, Git changes, and session history
- Local Ollama models and configurable OpenAI-compatible APIs
- Integration with installed Codex, Claude Code, Cursor, and Antigravity CLIs
- Project-local plugins and MCP servers over stdio
- Parallel read-only subagents and project ZIP export

## Windows desktop app

Download [ZCoder-Gray.exe](dist/ZCoder-Gray.exe) from the repository and launch it. Local inference requires a separately installed Ollama runtime and model. Machine-specific Ollama paths are not included.

## Getting started

Install Rust with [rustup](https://rustup.rs/) and the native linker tools for your platform. On Windows, the MSVC toolchain requires Visual Studio Build Tools with the C++ workload.

From the repository directory, run

```sh
cargo run
```

Select **Open project…** and choose a directory. Configure a model under **Providers & agents** before sending a task.

## Models and agents

For local inference, install and start [Ollama](https://ollama.com/download). ZCoder connects to `127.0.0.1:11434`. Download a model, for example

```sh
ollama pull qwen2.5-coder:7b
```

Refresh the model list in ZCoder and select the model. API mode supports a custom base URL and model ID. The catalog includes presets from [models.dev](https://models.dev); availability varies by provider. API keys remain in memory.

CLI agents require their respective command-line programs to be installed and signed in separately.

## Project configuration

Sessions are saved under `.zcoder/sessions.json` in the selected project and may contain conversation text and project content. Review this file before sharing it.

Use **Plugins → Edit MCP config** to configure stdio servers. An example configuration is

```json
{
  "mcpServers": {
    "example": {
      "command": "path-to-mcp-server",
      "args": []
    }
  }
}
```

MCP support currently starts a fresh process per call. HTTP transports and persistent server sessions are unsupported.

Plugins can be defined with JSON manifests in `.zcoder/plugins/`. See [architecture notes](ARCHITECTURE.md) for implementation details.

## Development

```sh
cargo test
cargo fmt --check
```

The desktop UI uses egui. The agent worker runs in the background and uses a JSON action protocol. The current implementation does not stream tokens or provide task cancellation.

See [design notes](DESIGN.md) and the [Figma design](https://www.figma.com/design/CO665VAUsYgkRj5rSRjHLV).

## License

ZCoder is available under the [MIT License](LICENSE).
