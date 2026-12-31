# Getting started with Ditfa Code CLI

Install the CLI using the [README installation guide](../README.md#install), then confirm `ditfa --version` works in a new terminal.

## Connect your account

Open a project and start Ditfa:

```sh
cd my-project
ditfa
```

Choose **Sign in with Ditfa** and confirm the one-time code in the browser, or paste an API key from [chat.ditfa.com/api-keys](https://chat.ditfa.com/api-keys). For CI and scripts, set `DITFA_API_KEY` instead: `export DITFA_API_KEY="your-ditfa-api-key"` in macOS and Linux, `$env:DITFA_API_KEY = "your-ditfa-api-key"` in PowerShell. Never commit your API key. To use another provider or a local model, follow [PROVIDERS.md](../PROVIDERS.md).

## Try a small task

Ask the agent to explain the project before requesting edits. Keep your work in version control, review patches and command approvals, and run your project's checks before accepting a change.

| Command | Purpose |
| --- | --- |
| `ditfa` | Start an interactive session in the current directory |
| `ditfa exec "explain the parser"` | Run a task without the interactive UI |
| `ditfa resume` | Select an earlier session to continue |
| `ditfa codex`, `ditfa claude`, `ditfa agy` | Open that app on your Ditfa account for one session |
| `ditfa --help` | Inspect the flags supported by your installed version |

Read [sandbox and approvals](sandbox.md) before granting broader execution permissions. For setup problems, check the key and selected provider, confirm that your account can access the requested model, and consult [Discussions](https://github.com/ditfa-dev/ditfa-code/discussions). Report reproducible bugs with your CLI version and operating system, with sensitive data removed.
