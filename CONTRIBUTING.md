# Contributing to reBrowser

Thanks for your interest in contributing to reBrowser. Whether you are reporting a bug, fixing an issue, improving documentation, or proposing a feature, contributions are welcome.

## Project layout

| Area | What it covers | Stack |
|---|---|---|
| **[Agent platform](packages/reBrowser-agent/CONTRIBUTING.md)** | Cockpit new tab, MCP server, session replay, side-panel assistant, settings | TypeScript, React, Rust, Bun |
| **CLI** | Driving reBrowser from a terminal or coding agent | Go |
| **Browser** | Chromium patches, build system, platform packaging | C++, Python |

## Prerequisites

**Use Bun** for `packages/reBrowser-agent`. The workspace pins the Bun version in `packages/reBrowser-agent/package.json` and rejects npm, yarn, and pnpm. Install Bun from [bun.sh](https://bun.sh/docs/installation).

## Browser development

Only needed if you are changing Chromium patches or packaging rather than the agent platform.

You will need roughly 100 GB of free disk space for the Chromium checkout and build, 16 GB+ RAM, Python 3.12+ with [uv](https://docs.astral.sh/uv/), and your platform toolchain (Xcode command line tools on macOS, `build-essential` on Linux, or Visual Studio Build Tools on Windows).

See [docs/remocode-development.md](docs/remocode-development.md) and [packages/reBrowser/bos_build/README.md](packages/reBrowser/bos_build/README.md) for setup and build commands.

## Opening a pull request

- **Use [Conventional Commits](https://www.conventionalcommits.org/)** for PR titles and commit messages.
- **Explain what changed and why** in the PR description.
- **Include screenshots or a short recording** for UI changes.
- **Reference the related issue** (for example, `Fixes #123`).

Run checks locally before pushing:

```bash
cd packages/reBrowser-agent
bun run check
bun test
```

## Reporting issues & getting help

- **Bug reports:** [Open an issue](https://github.com/BlueOriginAI/reBrowser/issues/new/choose) with reproduction steps, expected vs. actual behavior, and your OS/version.
- **Feature requests & discussion:** [GitHub Issues](https://github.com/BlueOriginAI/reBrowser/issues) or [GitHub Discussions](https://github.com/BlueOriginAI/reBrowser/discussions).
- **Security issues:** Do not open a public issue. Follow [SECURITY.md](.github/SECURITY.md) to submit a private security advisory.

## License

By contributing, you agree that your contributions are licensed under the [GNU AGPL-3.0](LICENSE).
