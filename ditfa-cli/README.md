<p align="center">
  <img src="https://raw.githubusercontent.com/ditfa-dev/ditfa-code/main/.github/assets/ditfa-logo.png" alt="Ditfa logo" width="180">
</p>

# Ditfa Code: an AI coding agent for your terminal

**Ditfa Code CLI** is the terminal coding agent from [Ditfa](https://ditfa.com), built in Rust and published on npm as `@ditfa/code`. Open it in your project: it reads the codebase, proposes edits you can review and runs commands under the sandbox and approval rules you choose.

```sh
npm install -g @ditfa/code
```

Requires Node.js 18 or newer. Runs on macOS, Linux and Windows, on x64 and arm64.

If you still have the old `@ditfa/cli` package installed, remove it first: `npm uninstall -g @ditfa/cli`.

## First run

```sh
cd my-project
ditfa
```

The first run offers two ways to connect your Ditfa account (Plus, Pro or Premium):

- **Sign in with Ditfa:** confirm a one-time code in the browser. `ditfa login` does the same from the shell.
- **Use an API key:** paste a key from [chat.ditfa.com/api-keys](https://chat.ditfa.com/api-keys), or set `DITFA_API_KEY` for CI and scripts.

You can also use another [model provider](#model-providers) with your own key, or a local model.

## Commands

| Command | What it does |
| --- | --- |
| `ditfa` | Start an interactive session in the current folder |
| `ditfa exec "<task>"` | Run a task non-interactively, for scripts and CI |
| `ditfa review` | Run a code review |
| `ditfa resume` | Continue an earlier session |
| `ditfa login` / `ditfa logout` | Sign in or remove stored credentials |
| `ditfa mcp` | Manage Model Context Protocol servers |
| `ditfa codex` / `ditfa claude` / `ditfa agy` | Open Codex, Claude Code, Antigravity CLI on your Ditfa models, for one session |
| `ditfa doctor` | Check the installation, configuration and sign-in |
| `ditfa update` | Update to the latest version |

Run `ditfa --help` for the full list. `ditfa codex`, `ditfa claude` and `ditfa agy` need that app to be installed.

## Model providers

Ditfa is the default. OpenAI, Anthropic, Google Gemini, OpenRouter, DeepSeek, Amazon Bedrock, Ollama, LM Studio and other OpenAI-compatible servers work too.

```sh
export ANTHROPIC_API_KEY="your-provider-api-key"
ditfa -c model_provider=anthropic -m YOUR_MODEL_ID

# Or a local Ollama server.
ditfa --oss --local-provider ollama
```

Environment variables and custom endpoints are listed in [PROVIDERS.md](https://github.com/ditfa-dev/ditfa-code/blob/main/PROVIDERS.md).

## Links

- [Website](https://ditfa.com) and [downloads without npm](https://ditfa.com/downloads#terminal)
- [Source code on GitHub](https://github.com/ditfa-dev/ditfa-code)
- [Getting started](https://github.com/ditfa-dev/ditfa-code/blob/main/docs/getting-started.md)
- [Sandbox and approvals](https://github.com/ditfa-dev/ditfa-code/blob/main/docs/sandbox.md)
- [Report a bug](https://github.com/ditfa-dev/ditfa-code/issues) or [ask a question](https://github.com/ditfa-dev/ditfa-code/discussions)
- [Security policy](https://github.com/ditfa-dev/ditfa-code/security/policy)

## License

[Apache-2.0](https://github.com/ditfa-dev/ditfa-code/blob/main/LICENSE). Ditfa Code is derived from an Apache-2.0 project by OpenAI; see [NOTICE](https://github.com/ditfa-dev/ditfa-code/blob/main/NOTICE). Third-party model names and trademarks belong to their respective owners.
