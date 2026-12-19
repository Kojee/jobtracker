# JobTracker

Local-first job application tracker for engineers who use a coding agent. The desktop app (macOS, Windows) owns
the data, scrapes careers pages, compiles LaTeX CVs and cover letters, and runs a local MCP server. Your own
agent (Claude Code, Claude Desktop, Cursor, ...) does the thinking through MCP tools and prompts.

Installing the macOS app and connecting an agent: `INSTALL.md`.

Rewrite of the Django/Vue prototype in `~/repos/job-app`. Plan: `docs/native-rewrite-plan.md`. Rules for work
packages: `CONTRACTS.md`.

```
cargo test --workspace                 # core
cargo run -p jobtracker-cli -- --help  # headless CLI
```

## License

MIT: see [LICENSE](LICENSE).
