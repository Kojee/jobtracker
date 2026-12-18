# Installing JobTracker

This guide follows macOS. On Windows the steps are the same except for installing, updating and removing the app: see
[On Windows](#on-windows).

JobTracker keeps your job search on your computer: companies, positions, CVs, applications. It has no AI of its own.
Your coding agent (Claude Code, or another MCP client) does the reading and scoring by calling the app's local
server. Nothing leaves your machine except the requests your agent and the careers-page scans make.

The app has this guide built in: **Get started** in the sidebar (or Help → Get Started) shows the same steps with
your own paths and commands, and ticks each one off as it is done (on Windows: also with F1). A new install opens on that page. Section 1
below is the part you need before the app runs.

Building from source instead: see `apps/macos/README.md`.

## What you need

- A Mac with Apple Silicon, macOS 14 or later.
- [Claude Code](https://claude.com/claude-code), [Antigravity](https://antigravity.google) (Gemini), or another MCP
  client that speaks streamable HTTP (Cursor, Claude Desktop through a bridge). This guide follows Claude Code;
  [Connect Antigravity](#connect-antigravity) has the Antigravity steps.
- Your CV. A LaTeX file (`.tex`) is needed for tailored CVs (`/tailor`, `/prep`); `.pdf`, `.txt` and `.docx` are
  enough for the profile and for scoring positions.
- Optional: Chrome, for the extension that fills application forms.

## 1. Install the app

1. Unzip the download (`JobTracker-macos-arm64.zip`, or the same name with a version) and drag `JobTracker.app` into `/Applications`. Do this before the first launch: the
   plugin is installed from a folder inside the app, so the app must not move afterwards.
2. The app is not signed with an Apple developer certificate, so macOS blocks it the first time. Allow it with one
   command in Terminal:

   ```sh
   xattr -dr com.apple.quarantine /Applications/JobTracker.app
   ```

   Or without Terminal: open the app, dismiss the warning, then go to System Settings → Privacy & Security, scroll
   to Security and press **Open Anyway** (on macOS 14: right-click the app → Open → Open). If compiling a CV fails
   later after using this route, run the command above.
3. Open JobTracker. The toolbar shows a green dot and "Server on :47831" when the local server is running.

Your data lives in `~/Library/Application Support/JobTracker`. Back up that folder to back up everything.

## 2. Connect Claude Code

Open **Connect** in the app's sidebar. The "Connect Claude Code" card has every command below with your own path,
token and port filled in, each with a Copy button. Use those rather than typing these:

```sh
claude plugin marketplace add /Applications/JobTracker.app/Contents/Resources/plugin
claude plugin install jobtracker@jobtracker
```

Claude Code then asks for two values: the **token** and the **port**, both shown on the Connect screen. Restart
Claude Code and run `/mcp`: it should list `jobtracker` as connected.

The plugin adds six commands. Type the short name and pick the `jobtracker:` entry from the menu: `/scan`,
`/match`, `/skills`, `/profile`, `/tailor`, `/prep`. The app must be running while you use them.

Other clients: the "Other MCP clients" card on the same screen has the configuration for Cursor, Claude Desktop and
plain HTTP. There the six workflows appear as MCP prompts with the same names.

### Connect Antigravity

The app ships an Antigravity plugin with the same six commands and the connection to the app. The **Connect
Antigravity** card on the Connect screen installs it with one button and walks through the rest. To do it by hand,
copy it into Antigravity's plugin folder:

```sh
mkdir -p ~/.gemini/config/plugins
cp -R /Applications/JobTracker.app/Contents/Resources/plugin/antigravity/jobtracker ~/.gemini/config/plugins/
```

Then in Antigravity open the plugin settings, pick **jobtracker** and fill in the two fields: the **token** and the
**port** (47831 unless you changed it), both shown on the app's Connect screen. The plugin stays off until they are
filled in; turn it on. If it is not listed yet, restart Antigravity.

The six commands are `/scan`, `/match`, `/skills`, `/profile`, `/tailor` and `/prep`. The first time the agent uses
one of the app's tools, Antigravity asks for permission; allow the `jobtracker` tools. Every other tool (listing,
editing, deleting and undoing companies, positions, comments, answers and the profile) works the same as in Claude
Code.

Antigravity keeps its own copy of the plugin, so after updating JobTracker press **Update the plugin** on the card,
or run the `cp` command again (your token and port are kept).

## 3. First run

Do these in order; each step feeds the next.

1. **Profile → Upload CV.**
2. In Claude Code: `/profile`. It reads the CV and writes the structured profile. Check it on the Profile page.
3. **Profile → Preferences.** Free text. Say where you want to work, where you may work without sponsorship, the
   seniority you are after, a salary floor, company types, and anything you rule out. `/match` scores against this,
   so a line here changes every score.
4. **Profile → Scan filters.** Title keywords and locations to keep or drop when positions are discovered. Empty
   means no filtering.
5. **Companies → Add company**, one per company, with its careers page URL.
6. `/scan` fetches every careers page and stores the open positions.
7. `/match` scores them from 0 to 100 with a short reason. 70 and above means apply.
8. `/tailor <position id>` adapts your CV to one posting; `/prep` prepares a batch (CV, cover letter, answers) and
   puts it in the **Apply** queue for you to review.

The first time a CV is compiled, the app downloads about 55 MB of LaTeX packages. Allow a minute or two and a
network connection; later compiles take a few seconds.

## 4. Chrome extension (optional)

The Connect screen's "Chrome extension" card shows the folder and the values to paste.

1. Open `chrome://extensions` and turn on Developer mode.
2. Click **Load unpacked** and select the extension folder shown on the card.
3. Open the extension's options (right-click its icon → Options), paste the server URL and the token, and press
   **Test connection**.

On an application form, click the extension icon and **Autofill this form**. It uses Profile → Application fields
and Saved answers, plus the CV and letter prepared for that position.

## Updating

1. Quit JobTracker and replace the app in `/Applications` with the new one. Your data is not touched.
2. Allow the new app as in step 1.2.
3. Refresh the plugin, then restart Claude Code:

   ```sh
   claude plugin marketplace update jobtracker
   claude plugin update jobtracker@jobtracker
   ```

   If the commands still behave like the old version, reinstall the plugin and enter the token again:

   ```sh
   claude plugin marketplace remove jobtracker
   claude plugin marketplace add /Applications/JobTracker.app/Contents/Resources/plugin
   claude plugin install jobtracker@jobtracker
   ```

## If something does not work

- **`/mcp` does not show `jobtracker` as connected.** Is the app running with the green dot? Does the token match
  the one on the Connect screen? Change it with `claude plugin configure jobtracker@jobtracker`.
- **"The local server did not start".** Another program uses port 47831. Change the port on the Connect screen,
  then update the port in the plugin and in the extension's options.
- **`/match` says the profile is empty.** Upload a CV and run `/profile` first.
- **A CV does not compile.** The editor lists the LaTeX errors with line numbers. A first compile that times out
  usually means the package download was slow: compile again.

## Removing it

Delete `/Applications/JobTracker.app` and, to remove your data too, `~/Library/Application Support/JobTracker`.
Remove the plugin with `claude plugin uninstall jobtracker@jobtracker` and
`claude plugin marketplace remove jobtracker`.

## On Windows

You need Windows 10 (version 2004) or later on an x64 PC. The app looks and works the same; these parts differ.

- **Install.** Run `JobTracker-Setup-<version>-x64.exe`. It is not signed, so SmartScreen may say "Windows protected
  your PC": choose **More info**, then **Run anyway**. It installs for your user only, without administrator rights,
  and you do not pick or move any folder. The server indicator is in the title bar.
- **Connect Claude Code.** Run the commands from the Connect page in PowerShell. The plugin folder is
  `%LOCALAPPDATA%\JobTracker\plugin`, a copy the app keeps up to date at a path that does not change.
- **Connect Antigravity.** Use the button on the Connect page, or copy the plugin in PowerShell, then continue as
  above:

  ```powershell
  New-Item -ItemType Directory -Force "$env:USERPROFILE\.gemini\config\plugins" | Out-Null
  Copy-Item -Recurse -Force "$env:LOCALAPPDATA\JobTracker\plugin\antigravity\jobtracker" "$env:USERPROFILE\.gemini\config\plugins\"
  ```
- **LaTeX.** The app comes with the packages most CVs use, so the first compile does not download 55 MB. A CV that
  needs another package downloads it the first time.
- **Extension.** It works in Chrome and Edge (`edge://extensions`).
- **Data.** It lives in `%LOCALAPPDATA%\JobTracker`.
- **Updating.** Run the newer setup file, open JobTracker once so it refreshes its copy of the plugin, then refresh
  the plugin in Claude Code with the same commands as above. To reinstall it, use the plugin folder above.
- **Removing it.** Windows Settings → Apps → Installed apps. Your data stays; delete `%LOCALAPPDATA%\JobTracker` to
  remove it too. Remove the plugin with the commands above.
