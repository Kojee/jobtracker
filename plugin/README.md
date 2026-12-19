# Job Tracker plugin for Claude Code

Connects Claude Code to the Job Tracker app's local MCP server and adds six skills:

| Skill | What it does |
|---|---|
| `/scan` | Fetch every careers page, read the ones that are not standard job boards, process browser captures, fetch descriptions |
| `/match` | Score open positions against your profile and preferences (0-100 with a rationale) |
| `/skills` | Extract the technologies each posting asks for and mark the ones you already know |
| `/profile` | Build the structured profile from your uploaded CV |
| `/tailor <position id>` | Tailor your LaTeX CV to one posting, saved as a revision you can diff and undo |
| `/prep [N]` | Prepare a batch of applications (CV, cover letter, answers), one subagent per position |

The app owns the data and does the scraping and LaTeX compilation; the skills only call its MCP tools. The app must
be running while you use them.

## Install

The plugin folder is also a one-plugin marketplace (`.claude-plugin/marketplace.json`), so it installs from a local
path (the app's "Connect your agent" screen shows the exact path of the copy bundled with the app):

```
claude plugin marketplace add /path/to/plugin
claude plugin install jobtracker@jobtracker
```

or, inside Claude Code: `/plugin marketplace add /path/to/plugin`, then `/plugin install jobtracker@jobtracker`.
When the plugin is enabled Claude Code asks for two values (change them later with `/config` or
`claude plugin configure jobtracker`):

- **token** (required, stored in the system keychain): the bearer token from the app's **Connect your agent**
  screen. The app generates it on first run.
- **port** (default `47831`): the port shown on the same screen.

Restart Claude Code after installing; `/mcp` should list the plugin's `jobtracker` server as connected.

For development, load the folder without installing: `claude --plugin-dir /path/to/plugin`.

### How the server is declared

`.mcp.json`:

```json
{
  "mcpServers": {
    "jobtracker": {
      "type": "http",
      "url": "http://127.0.0.1:${user_config.port}/mcp",
      "headers": { "Authorization": "Bearer ${user_config.token}" }
    }
  }
}
```

`type: "http"` is Claude Code's name for the streamable HTTP transport. `${user_config.KEY}` is substituted from the
`userConfig` options in `.claude-plugin/plugin.json` (the token is `sensitive`, so it lives in the keychain, not in
`settings.json`). This follows the Claude Code plugin reference as of v2.1.316; `claude plugin validate` passes.
If you prefer an environment variable instead (for example in CI), replace the header value with
`Bearer ${JOBTRACKER_TOKEN}` (Claude Code documents `${VAR}` / `${VAR:-default}` expansion in MCP server `url`
and `headers`; not tested here with plugin-provided servers).

## Other MCP clients

Any client that speaks streamable HTTP can use the same server. Point it at `http://127.0.0.1:47831/mcp` with the
header `Authorization: Bearer <token>`. Example (Cursor `~/.cursor/mcp.json`, and most clients with a similar
`mcpServers` block):

```json
{
  "mcpServers": {
    "jobtracker": {
      "url": "http://127.0.0.1:47831/mcp",
      "headers": { "Authorization": "Bearer <token from Connect your agent>" }
    }
  }
}
```

### Antigravity

`antigravity/jobtracker/` is a native Antigravity plugin: `plugin.json`, the six skills, and an `mcp_config.json`
whose `url` and `Authorization` header use `${port}` and `${token}`, declared as `variables` so Antigravity asks for
them on the plugin's settings page (the plugin starts disabled until they are filled in). Install it by copying the
folder to `~/.gemini/config/plugins/` (steps in `INSTALL.md`). Antigravity prefixes the server name with the
plugin's, so its tools show up as `jobtracker_jobtracker/<tool>`.

Its skills are generated from the MCP prompts (`core/crates/mcp/prompts/*.md`), with each `{{argument}}` replaced
by a pointer to what the user typed. Don't edit them: change the prompt, then run
`JOBTRACKER_BLESS=1 cargo test -p jobtracker-mcp antigravity`. The test fails when they are stale.

Clients that only speak stdio can use a bridge such as `npx mcp-remote http://127.0.0.1:47831/mcp --header
"Authorization: Bearer <token>"`.

The server also exposes the six workflows as **MCP prompts** named `scan`, `match`, `skills`, `profile`, `tailor`
and `prep` (pick them from the client's prompt or slash-command menu): the same instructions as the skills, without
Claude Code features. `/prep` runs the positions one after another there, or in parallel sub-agents when the client
has them.

The prompt text is not part of this plugin: it lives in `core/crates/mcp/prompts/*.md` and is compiled into the app
(rebuild the core after editing one). `scan`, `skills` and `profile` must stay identical to their `SKILL.md`, and the
Calibration section of `match` to `skills/match/calibration.md`; `cargo test -p jobtracker-mcp` fails when they drift.

### Prompt file format (read by the Rust MCP server)

YAML frontmatter with `name`, `description` and an optional `arguments` list (`name`, `description`, `required`),
then the prompt body in Markdown. The server replaces `{{<argument name>}}` in the body with the argument's value,
or with an empty string when the client did not pass it.

## Tools

The skills use these tools (inputs and outputs are defined in `core/crates/types/src/mcp.rs`):

- scan: `start_scan`, `get_run`, `list_runs`, `cancel_run`, `start_fetch_details`, `get_snapshot_text`, `apply_scan`,
  `create_company`, `update_company`, `list_captures`, `get_capture_text`, `apply_capture`, `skip_capture`, `status`;
  `scan_companies` and `fetch_details` remain for older skills (they start a run and wait up to 20 s)
- match, skills, profile: `export_matches`, `apply_matches`, `export_skills`, `apply_skills`, `list_skills`,
  `export_profile`, `apply_profile`
- documents: `find_positions`, `export_tailor`, `apply_tailor`, `compile_latex`, `export_prep`, `apply_prep`

Beyond the skills, these let an agent do anything the app does (ask it in plain words: "mark the Acme role as
applied", "delete Globex", "what did you change today?"):

- records: `list_companies`, `list_positions`, `get_position`, `create_position`, `update_positions`,
  `add_comment`, `update_comment`, `list_answers`, `save_answer`, `update_profile`
- deleting and undoing: `delete_item`, `list_changes`, `undo_change`

Every write returns a `change_id`; `undo_change` reverts it, all or nothing. Deleted positions stay out of later
scans; adding the same posting again restores it. Read-only tools are marked `readOnlyHint` and `delete_item` and
`undo_change` `destructiveHint`, so clients that ask before risky calls can tell them apart.
