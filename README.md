![Ditfa Code: an AI coding agent for your terminal](.github/assets/banner.svg)

# Ditfa Code

**An AI coding agent for your terminal, built in Rust.** This repository holds the Ditfa Code CLI and the engine behind the [editor extension](https://github.com/ditfa-dev/ditfa-code-extension). Read a codebase, make reviewable edits and run commands with configurable sandbox and approval controls. Choose Ditfa, another supported model provider, or a local model.

[![CI](https://github.com/ditfa-dev/ditfa-code/actions/workflows/ci.yml/badge.svg)](https://github.com/ditfa-dev/ditfa-code/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/ditfa-dev/ditfa-code?color=558ebd)](https://github.com/ditfa-dev/ditfa-code/releases/latest)
[![License: Apache 2.0](https://img.shields.io/badge/license-Apache%202.0-558ebd)](LICENSE)

[Website](https://ditfa.com) · [Downloads](https://ditfa.com/downloads#terminal) · [Getting started](docs/getting-started.md) · [Model providers](PROVIDERS.md) · [Discussions](https://github.com/ditfa-dev/ditfa-code/discussions)

## Install

### macOS and Linux

Download the installer, review it, then run it:

```sh
curl -fsSL https://github.com/ditfa-dev/ditfa-code/releases/latest/download/install.sh -o install.sh
# Review install.sh before running it.
sh install.sh
ditfa --version
```

### Windows PowerShell

```powershell
Invoke-WebRequest https://github.com/ditfa-dev/ditfa-code/releases/latest/download/install.ps1 -OutFile install.ps1
# Review install.ps1 before running it.
& .\install.ps1
ditfa --version
```

### npm

With Node.js 18 or newer, on any supported platform:

```sh
npm install -g @ditfa/code
ditfa --version
```

If you still have the old `@ditfa/cli` package installed, remove it first: `npm uninstall -g @ditfa/cli`.

### Manual download

Download an archive and `SHA256SUMS` from the [latest release](https://github.com/ditfa-dev/ditfa-code/releases/latest). Builds are available for macOS, Linux and Windows on x64 and arm64; availability can vary by release. The native installers verify the archive checksum. See [installation details](docs/install.md) for building from source.

## Start your first task

Open a project and sign in with your Ditfa account (Plus, Pro or Premium):

```sh
cd my-project
ditfa
```

The first run offers two ways to connect:

- **Sign in with Ditfa:** confirm a one-time code in the browser. `ditfa login` does the same from the shell.
- **Use an API key:** paste a key from [chat.ditfa.com/api-keys](https://chat.ditfa.com/api-keys), or set `DITFA_API_KEY` for CI and scripts. It overrides the key saved by sign-in. Keep keys out of source control.

Ditfa then uses your plan's default model; `/model` lists every model your plan includes.

Try: **“Explain this project and suggest a small improvement.”** Review the proposed edits and command approvals before accepting changes.

For a task from a script:

```sh
ditfa exec "add unit tests for the parser and make them pass"
```

## Use your Ditfa models in other coding apps

With one of these apps installed, open it on your Ditfa account for a single session:

```sh
ditfa codex
ditfa claude
ditfa agy
```

Everything after the app's name goes to the app, so `ditfa claude -c` continues its last conversation. The app's saved settings stay as they are, and usage counts on your Ditfa plan.

## Choose how you work

| Capability | What you can do |
| --- | --- |
| Code editing | Inspect files, propose patches and run project commands locally. |
| Model providers | Use Ditfa, OpenAI, Anthropic, Gemini, OpenRouter, DeepSeek or an OpenAI-compatible endpoint. |
| Local models | Connect Ollama, LM Studio or another compatible local server. |
| Execution controls | Configure sandbox access and command approval policies for your workflow. |
| Persistent sessions | Continue earlier work with `ditfa resume`. |
| MCP and skills | Connect tools through Model Context Protocol and add reusable workflows and `AGENTS.md` instructions. |
| Automation | Use `ditfa exec`, JSON output and output schemas in scripts. |
| Editor integration | Use the [extension for VS Code, Cursor and Windsurf](https://github.com/ditfa-dev/ditfa-code-extension) or the [SDKs](sdk). |

### Bring a model provider

Set the provider's API key and select a model available to your account:

```sh
export ANTHROPIC_API_KEY="your-provider-api-key"
ditfa -c model_provider=anthropic -m YOUR_MODEL_ID

# Or connect a local Ollama server.
ditfa --oss --local-provider ollama
```

Provider and model support depend on the endpoint and account you use. See [PROVIDERS.md](PROVIDERS.md) for exact environment variables, wire protocols and custom endpoints.

## Documentation

| Guide | Start here for |
| --- | --- |
| [Getting started](docs/getting-started.md) | Your first session, common commands and setup checks |
| [Model providers](PROVIDERS.md) | Hosted providers, API keys and local models |
| [Sandbox and approvals](docs/sandbox.md) | Execution boundaries and safer workflows |
| [Configuration](docs/config.md) | Configuration entry points |
| [Contributing](CONTRIBUTING.md) | Development setup and pull requests |
| [Security policy](SECURITY.md) | Private vulnerability reporting |

## Build and contribute

Install Rust through rustup; the repository pins its toolchain in `ditfa-rs/rust-toolchain.toml`.

```sh
git clone https://github.com/ditfa-dev/ditfa-code.git
cd ditfa-code/ditfa-rs
cargo build --release --bin ditfa
./target/release/ditfa --version
```

The Rust workspace is large. Use `cargo build -j 2` to limit parallel compilation on smaller machines. Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.

## Help and feedback

- **Questions and ideas:** [GitHub Discussions](https://github.com/ditfa-dev/ditfa-code/discussions).
- **Reproducible bugs:** [open an issue](https://github.com/ditfa-dev/ditfa-code/issues/new/choose), including your version, operating system and reproduction steps. Remove keys, private code and personal information from logs.
- **Security vulnerabilities:** use [private reporting](https://github.com/ditfa-dev/ditfa-code/security/advisories/new), as described in [SECURITY.md](SECURITY.md).
- **Desktop downloads:** visit [ditfa-releases](https://github.com/ditfa-dev/ditfa-releases).

## License and attribution

Ditfa Code is licensed under [Apache-2.0](LICENSE). It is derived from an Apache-2.0 project by OpenAI. See [NOTICE](NOTICE) for attribution. Third-party model names and trademarks belong to their respective owners.
