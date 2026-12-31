<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img src="assets/logo.svg" alt="Gatekeeper" width="260">
  </picture>
</h1>

<p align="center"><strong>Link router for Windows</strong></p>

Gatekeeper decides which browser, browser profile or app opens each link you
click in Windows. Work links can go to your work profile, Steam links to Steam,
and everything else to your usual browser.

It is also a browser picker: hold <kbd>Shift</kbd> while clicking a link and
choose for yourself in a small popup next to the cursor.

## What it does

- **Rules** match by website, by the app you clicked in, by both, or by a
  pattern for the whole address. The first match wins, and a tester shows which
  rule a link would use. A rule can also open links in a private window,
  or block them.
- **Suggested rules** come from what you keep picking in the popup.
- **Spaces**, such as Work or Gaming, have their own browsers, apps, popup,
  rules and history. Switch in the settings or the notification area, with a key,
  or by schedule.
- **Schedules**: a rule can apply only on certain days, times and dates.
- **Web apps** you installed from Chrome, Edge and other Chromium browsers can open
  links too, such as YouTube links in the YouTube window.
- **Popup** with your browsers and the apps that can open the link. It can also
  copy the link, show it as a QR code for your phone, open it in a private window,
  or remember your choice.
- **Copied links**: press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>G</kbd> in any program
  to choose where the link you copied opens. You can change the key.
- **Second chance**: open the last link somewhere else, from the notification area.
- **Browser profiles** of Chrome, Edge, Brave, Firefox and others are found for
  you.
- **Cleaner links**, if you turn it on: skip redirect pages and remove tracking
  parameters such as `utm_source`.
- **History** of where each link went, which you can search, delete by day, or
  turn off.
- **Export and import** of all settings.

### Popup keys

| Key | Does |
|---|---|
| The key shown next to an entry | Opens the link there |
| <kbd>↑</kbd> <kbd>↓</kbd>, then <kbd>Enter</kbd> | Chooses an entry |
| <kbd>Ctrl</kbd>+<kbd>K</kbd> | Filters the list |
| <kbd>Ctrl</kbd>+<kbd>C</kbd> | Copies the link |
| <kbd>Ctrl</kbd>+<kbd>P</kbd> | Switches to a private window |
| <kbd>Ctrl</kbd>+<kbd>Q</kbd> | Shows a QR code of the link |
| <kbd>Tab</kbd> | Remembers the choice for this site or app |
| <kbd>Esc</kbd> | Closes the popup |

## Install

You need 64-bit Windows 10 (version 1809 or newer) or Windows 11. So far it has
only been tested on one Windows 11 PC.

1. Download `Gatekeeper-Setup-<version>.exe` from the
   [releases page](../../releases/latest) and run it. It installs for your user
   only and needs no administrator rights.
2. Choose Gatekeeper for HTTP and HTTPS in **Windows Settings › Apps › Default
   apps**. Windows doesn't let programs do that themselves.

Gatekeeper tells you when there is a newer version. Under **About** in its
settings you can let it install them by itself, or turn the check off. Running a
newer setup file works too. Your settings and history stay.

The setup file and programs have no Windows code-signing certificate, so Windows
or your antivirus may warn about them.

The settings window needs the Microsoft Edge WebView2 Runtime. Windows 11
includes it, and the setup tells you if it's missing.

### Uninstall

Use **Windows Settings › Apps › Installed apps**. You're asked whether to delete
your settings and history too. Then choose your browser as the default again.

### Build it yourself

You need [Rust](https://rustup.rs) 1.92 or newer with the Visual Studio C++ build
tools, [Node.js](https://nodejs.org) 22.12 or newer, and
[Inno Setup](https://jrsoftware.org/isinfo.php) 6.7 or newer. In the project
folder, run:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-installer.ps1
```

The setup file is then in `target\installer`.

## Privacy

Gatekeeper has no account and no telemetry. It only passes links to the program
that opens them.

Its own code connects to the internet for one thing: once a day it asks GitHub
for the newest version, and it downloads that if you want it. The request says
nothing about you or your links, but GitHub sees your IP address, as any website
does. You can turn this off under **About**.

These stay in `%APPDATA%\Gatekeeper` on your computer:

- **Settings:** your browsers, apps, rules and spaces.
- **History:** the time, the full address, the app it came from, the space that was on and
  where it was opened. Full addresses can contain private information, such as sign-in links.
  You can turn history off in Settings. Links that you or a rule open in a
  private window are left out. Suggested rules are worked out from the history,
  on your computer.
- **Updates:** what the last check found, and a downloaded setup file.
- **Log:** errors and technical events, for problem reports. You see a report
  before you copy it, and nothing is sent.

Two things are never saved: the last link, which is kept in memory so you can open
it again, and what you copied, which is read only when you press the key for it.

The settings window is drawn by Microsoft's WebView2, which can send its own
diagnostic data and crash reports to Microsoft. See
[Microsoft's description](https://learn.microsoft.com/microsoft-edge/webview2/concepts/data-privacy).
Its cache is in `%LOCALAPPDATA%\app.gatekeeper.settings`.
The popup doesn't use WebView2.

## How it works

| Program | Job |
|---|---|
| `gatekeeper-shim.exe` | Windows starts it for each link. It hands the link over and exits. |
| `gatekeeperd.exe` | Waits in the notification area, applies your rules and shows the popup. |
| `gatekeeper-settings.exe` | The settings window. It only runs while open. |

If `gatekeeperd.exe` isn't running, the shim applies the rules itself, so links
still open.

## Development

The code is in `crates/core` (rules, settings, history), `crates/shim`,
`crates/daemon` and `apps/settings` (Tauri and Svelte).

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p gatekeeper-core -p gatekeeperd --features gatekeeper-core/history,gatekeeper-core/update
cargo build --release -p gatekeeperd -p gatekeeper-shim -p gatekeeper-e2e
cargo test --release -p gatekeeper-e2e
```

`scripts\test-installer.ps1` installs, updates and removes a separate test copy.
`scripts\install.ps1` and `scripts\uninstall.ps1` install a build without a setup
file.

In `apps/settings`, run `npm ci`, `npm run check` and `npx vitest run`.

After changing dependencies, run `npm ci` and then `node scripts/notices.mjs` to update the
third-party notices. Add `--check` to only check them.

### Publish a version

1. Raise the version in `Cargo.toml` and `apps/settings/package.json`, and add it
   to the top of `CHANGELOG.md`. The app shows that list under **About**, and the
   release gets the same notes. Push the commit.
2. Build the setup file and sign it:
   `node scripts\signing.mjs sign target\installer\Gatekeeper-Setup-<version>.exe`
3. Publish it with the [GitHub CLI](https://cli.github.com):
   `node scripts\publish.mjs target\installer\Gatekeeper-Setup-<version>.exe`

The last step refuses a wrong version, a missing or wrong signature, and a commit
that is not on GitHub. Afterwards it downloads the release and checks it the way
an installed copy does. Add `--dry-run` to only run the checks beforehand.

Only sign what you would ship: a signed file stays valid for every older version.
Keep a backup of the private key. Without it, installed copies cannot be updated.

Installed copies find it within a day. They only run a setup file that was signed
for that version with the private key belonging to
`crates/core/src/update/public-key.txt`. The key is not in this repository, so
publishing a release here is not enough to update anyone. If you publish your own
version of Gatekeeper, change the address in `crates/core/src/update/mod.rs` and
create your own key with `node scripts\signing.mjs create --replace` before you
build. The release notes are not signed, and neither is a setup file checked that
someone downloads by hand.

## Licence

[MIT](LICENSE). The licences of the included open-source software are in
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

Browser and product names and logos are trademarks of their owners, who neither
made nor endorse Gatekeeper.
