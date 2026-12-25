# Architecture notes

## Reference

[jcode](https://github.com/1jehuang/jcode) describes itself as a Rust coding-agent harness with a terminal UI and a shared background process for parallel agents. Its public Cargo workspace separates agent runtime, app core, TUI, providers, session types, storage, tools and swarm coordination into crates. This is a source-level architectural review of its README and Cargo manifest. No runtime profiling or binary analysis was performed.

ZCoder uses the separation between presentation and agent execution as a starting point. Its initial desktop implementation uses an in-process worker and a message channel. Subagents have independent conversation histories and read-only file tools. A shared daemon, cross-session coordination and the larger provider ecosystem remain future work.

## Design

The desktop uses an Operate-mode workspace informed by Impeccable. A persistent navigation rail supports project and session switching, the center holds the task conversation and composer, and the right inspector presents project files and previews. Dark graphite surfaces, violet accents and compact typography establish hierarchy. At narrower widths the inspector is hidden to preserve room for the conversation.

## Protocol

The model returns a single JSON action per turn. The runtime executes list and read actions locally, requests human approval for writes and process launches, and returns tool results to the model. Delegation launches independent read-only agents concurrently. Plugins are project-local executable manifests with stdin and stdout conventions.
