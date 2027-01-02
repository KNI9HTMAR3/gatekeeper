<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/logo-dark.svg">
    <img src="assets/logo.svg" alt="Betterlink" width="380">
  </picture>
</h1>

<p align="center"><strong>Link router for Windows</strong></p>

Betterlink decides which browser, browser profile or app opens each link you
click in Windows. Work links can go to your work profile, Steam links to Steam,
and everything else to your usual browser.

It is also a browser picker: hold <kbd>Shift</kbd> while clicking a link and
choose for yourself in a small popup next to the cursor.

## What it does

- **Rules** match by website, by the app you clicked in, by both, or by a
  pattern for the whole address, and if you like by the title of the window, such as
  one of two Slack workspaces. The first match wins, and a tester shows which
  rule a link would use. A rule can also open links in a private window,
  or block them.
- **Notice**: after a rule opened a link, a small notice says where, and lets you
  open it elsewhere or edit the rule. You can turn it off.
- **Outlook and Teams links**: rules see the real address behind a Safe Link, while the
  browser still opens the safe one.
- **Short links**, if you turn it on: rules see where a `bit.ly` link leads.
- **Suggested rules** come from what you keep picking in the popup.
- **Spaces**, such as Work or Gaming, have their own browsers, apps, popup,
  rules and history. Switch in the settings or the notification area, with a key,
  by schedule, or with the buttons below the taskbar preview of the settings.
- **Schedules**: a rule can apply only on certain days, times and dates.
- **Web apps** you installed from Chrome, Edge and other Chromium browsers can open
  links too, such as YouTube links in the YouTube window.
- **Popup** with your browsers and the apps that can open the link. It can also
  copy the link, show it as a QR code for your phone, open it in a private window,
  or remember your choice.
- **Copied links**: press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>G</kbd> in any program
  to choose where the link you copied opens. You can change the key.
- **Second chance**: open the last link somewhere else, from the notification area.
- **Browser extension** for links inside a browser, which Windows never hands to
  Betterlink. See [below](#browser-extension).
- **Browser profiles** of Chrome, Edge, Brave, Firefox and others are found for
  you.
- **Firefox containers** as places for links, with the [extension](#browser-extension).
- **Scripts and launchers** can open links [with commands](#commands).
- **Cleaner links**, if you turn it on: skip redirect pages and remove tracking
  parameters such as `utm_source`.
- **History** of where each link went, which you can search, delete by day, or
  turn off.
- **Export and import** of all settings.
- **13 languages**: English, German, Spanish, French, Italian, Dutch, Polish,
  Brazilian Portuguese, Turkish, Russian, Ukrainian, Japanese and Simplified Chinese.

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

### Commands

For scripts, and for launchers such as the Run window (<kbd>Win</kbd>+<kbd>R</kbd>):

| Command | Does |
|---|---|
| `betterlink open <link>` | Opens the link as if you clicked it |
| `betterlink open <link> --in "Chrome Work"` | Opens it in that browser or app |
| `betterlink open <link> --in "Chrome Work" --private` | The same in a private window |
| `betterlink ask <link>` | Shows the popup |
| `betterlink space <name>` | Switches to that space |
| `betterlink pause`, `betterlink resume` | Turns rules off and on |

In a Command Prompt or batch file, put `start` in front. In PowerShell, use
`Start-Process betterlink 'open https://example.com'`.

Programs that can only open links can use `betterlink://open?url=…`, with `&in=…` for a
certain browser or app, or `betterlink://ask?url=…`. The link has to be encoded, such as
`https%3A%2F%2Fexample.com`.

## Install

You need 64-bit Windows 10 (version 1809 or newer) or Windows 11. So far it has
only been tested on one Windows 11 PC.

1. Download `Betterlink-Setup-<version>.exe` from the
   [releases page](../../releases/latest) and run it. It installs for your user
   only and needs no administrator rights.
2. Choose Betterlink for HTTP and HTTPS in **Windows Settings › Apps › Default
   apps**. Windows doesn't let programs do that themselves.

Betterlink tells you when there is a newer version. Under **About** in its
settings you can let it install them by itself, or turn the check off. Running a
newer setup file works too. Your settings and history stay.

The setup file and programs have no Windows code-signing certificate, so Windows
or your antivirus may warn about them.

The settings window needs the Microsoft Edge WebView2 Runtime. Windows 11
includes it, and the setup tells you if it's missing.

### Browser extension

Windows only asks Betterlink about links you click in other programs. With the
extension you can also send links and pages from a browser:

- Right-click a link or page and choose **Open … somewhere else**, or press
  <kbd>Alt</kbd>+<kbd>Shift</kbd>+<kbd>G</kbd> for the page. The popup asks where.
- Click the Betterlink button in the toolbar and pick a browser or app there. If
  you selected several tabs, or the tab is in a group, you can send them all. The
  panel can also close them here afterwards and copy the address without tracking.
- **Website** in that panel shows which rule counts for the page you are on. You
  can make, change or delete it right there, or leave the website alone.
- **Spaces** switches to another space, if you have several.

The switches under **Settings** in the panel are off at first. The browser asks for
your permission when you turn one on:

- **Links I click:** your rules count if a link leads to another website.
- **Addresses I type:** the same for these and for bookmarks. The page starts to
  load here before it opens elsewhere, because browsers don't say earlier how you
  got there. A rule that asks every time is left out.
- **Alt + click:** shows the popup next to the link.
- **Mark pages:** the button in the toolbar shows an arrow if a rule opens the page
  somewhere else, and the panel offers to move it.
- **Remove tracking:** takes parts such as `utm_source` out of addresses. The list
  is the one in Betterlink's settings, read when the browser starts and when you
  open the panel.

It isn't in the browsers' stores yet, so you add it by hand:

- **Chrome, Edge, Brave, Vivaldi:** open `chrome://extensions`, turn on
  **Developer mode**, choose **Load unpacked** and pick
  `%LOCALAPPDATA%\Programs\Betterlink\extension`.
- **Firefox, Zen:** these only keep extensions that Mozilla has signed. To try it, build it
  as described below, open `about:debugging#/runtime/this-firefox`, choose
  **Load Temporary Add-on** and pick `target\extension\firefox\manifest.json`.
  It is gone after a restart.

If you have several profiles in one browser, choose under **Settings** in the panel
which one this is. Otherwise links meant for another profile of the same browser
stay where they are. The extension doesn't work in private windows.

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

Betterlink has no account and no telemetry. It only passes links to the program
that opens them.

Once a day it asks GitHub for the newest version, and it downloads that if you
want it. The request says nothing about you or your links, but GitHub sees your IP
address, as any website does. You can turn this off under **About**.

If you turn on **Short links**, which are off at first, Betterlink asks the shortening
service, such as `bit.ly`, where a short link leads before it opens. That service then
sees the link and your IP address, as it does when you open the link.

These stay in `%APPDATA%\Betterlink` on your computer:

- **Settings:** your browsers, apps, rules and spaces.
- **History:** the time, the full address, the app it came from, the space that was on and
  where it was opened. Full addresses can contain private information, such as sign-in links.
  You can turn history off in Settings. Links that you or a rule open in a
  private window are left out. Suggested rules are worked out from the history,
  on your computer.
- **Updates:** what the last check found, and a downloaded setup file.
- **Log:** errors and technical events, for problem reports. You see a report
  before you copy it, and nothing is sent.

Three things are never saved: the last link, which is kept in memory so you can open
it again, what you copied, which is read only when you press the key for it, and the
title of the window you clicked in, which is only compared with your rules.

The browser extension talks only to Betterlink on this computer. It passes on the
links and pages you send, the address of the page when you open its panel and,
with the switch for links on, each link to another website you press the mouse
button on. With the switches for typed addresses or for marking pages, it also
passes on the addresses of the pages you visit. None of this is saved, except for
links that then open somewhere else, which are in the history as always.
In Firefox it also passes on the names of your containers, which Betterlink keeps in
its settings so you can choose them.
It stores its own settings in the browser and has no access to websites
until you turn on one of its switches.

The settings window is drawn by Microsoft's WebView2, which can send its own
diagnostic data and crash reports to Microsoft. See
[Microsoft's description](https://learn.microsoft.com/microsoft-edge/webview2/concepts/data-privacy).
Its cache is in `%LOCALAPPDATA%\app.betterlink.settings`.
The popup doesn't use WebView2.

## How it works

| Program | Job |
|---|---|
| `betterlink-shim.exe` | Windows starts it for each link. It hands the link over and exits. |
| `betterlinkd.exe` | Waits in the notification area, applies your rules and shows the popup. |
| `betterlink-bridge.exe` | A browser starts it for the extension, and for nothing else. |
| `betterlink-settings.exe` | The settings window. It only runs while open. |

If `betterlinkd.exe` isn't running, the shim applies the rules itself, so links
still open.

## Development

All texts are in English in the code, and their translations in `i18n`.
`node scripts/texts.mjs` checks that none is missing. The website is made from `site`
by `node scripts/site.mjs`, which writes `docs`.

The code is in `crates/core` (rules, settings, history), `crates/shim`,
`crates/daemon`, `crates/bridge`, `extension` (plain JavaScript) and
`apps/settings` (Tauri and Svelte). `node scripts/build-extension.mjs` puts the
extension into `target/extension`.

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p betterlink-core -p betterlinkd -p betterlink-bridge --features betterlink-core/history,betterlink-core/update
cargo build --release -p betterlinkd -p betterlink-shim -p betterlink-bridge -p betterlink-e2e
cargo test --release -p betterlink-e2e
```

`scripts\test-installer.ps1` installs, updates and removes a separate test copy.
`scripts\install.ps1` and `scripts\uninstall.ps1` install a build without a setup
file.

In `apps/settings`, run `npm ci`, `npm run check` and `npx vitest run`.

After changing dependencies, run `npm ci` and then `node scripts/notices.mjs` to update the
third-party notices. Add `--check` to only check them.

### Publish a version

1. Raise the version in `Cargo.toml`, `apps/settings/package.json` and `RELEASE` in
   `site/layout.mjs`, run `node scripts/site.mjs`, and add the version
   to the top of `CHANGELOG.md`. The app shows that list under **About**, and the
   release gets the same notes. Push the commit.
2. Build the setup file and sign it:
   `node scripts\signing.mjs sign target\installer\Betterlink-Setup-<version>.exe`
3. Publish it with the [GitHub CLI](https://cli.github.com):
   `node scripts\publish.mjs target\installer\Betterlink-Setup-<version>.exe`

The last step refuses a wrong version, a missing or wrong signature, and a commit
that is not on GitHub. Afterwards it downloads the release and checks it the way
an installed copy does. Add `--dry-run` to only run the checks beforehand.

For winget, `node scripts\winget.mjs <setup file>` then writes the files for a pull
request to [winget-pkgs](https://github.com/microsoft/winget-pkgs). Test them with
`winget validate --manifest <folder>` first.

Only sign what you would ship: a signed file stays valid for every older version.
Keep a backup of the private key. Without it, installed copies cannot be updated.

Installed copies find it within a day. They only run a setup file that was signed
for that version with the private key belonging to
`crates/core/src/update/public-key.txt`. The key is not in this repository, so
publishing a release here is not enough to update anyone. If you publish your own
version of Betterlink, change the address in `crates/core/src/update/mod.rs` and
create your own key with `node scripts\signing.mjs create --replace` before you
build. The release notes are not signed, and neither is a setup file checked that
someone downloads by hand.

## Licence

[MIT](LICENSE). The licences of the included open-source software are in
[THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).

Browser and product names and logos are trademarks of their owners, who neither
made nor endorse Betterlink.
