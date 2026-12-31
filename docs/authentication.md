# Authentication

Run `ditfa login` and confirm the one-time code in the browser; the CLI then has its own key on your Ditfa plan. `ditfa logout` removes it from your computer.

For CI and scripts, create an API key at [chat.ditfa.com/api-keys](https://chat.ditfa.com/api-keys) and set `DITFA_API_KEY`, which overrides the saved sign-in. See the [quick start](getting-started.md) for macOS, Linux and PowerShell examples.

Other hosted providers use separate API keys and account permissions. Refer to [PROVIDERS.md](../PROVIDERS.md) for the supported environment variables and endpoints. Local providers may not require a hosted API key.

Keep keys out of source control, public issues and screenshots. Revoke any exposed key with its provider. For configuration help, use [Discussions](https://github.com/ditfa-dev/ditfa-code/discussions); for vulnerabilities, follow [SECURITY.md](../SECURITY.md).
