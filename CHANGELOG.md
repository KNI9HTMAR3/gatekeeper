# What's new

Betterlink shows the newest entry under **About**. Newest version first, in words
that make sense to someone who only uses the app. Every version here is also a
release on GitHub. Numbers in between were only tried out and never released:
what they changed is listed with the release after them.

## 0.15.0 (2027-01-02)

- Betterlink speaks 13 languages and follows the language of Windows: English, German,
  Spanish, French, Italian, Dutch, Polish, Brazilian Portuguese, Turkish, Russian,
  Ukrainian, Japanese and Simplified Chinese. You can choose another one in the settings.
- After a rule opens a link, a small notice says where. From there you can open the
  link elsewhere or edit the rule. You can turn it off.
- Rules see the real address behind Safe Links from Outlook and Teams. The browser
  still opens the safe one.
- Rules can also look at the title of the window you clicked in, for example to tell
  two Slack workspaces apart.
- Short links such as bit.ly: if you turn it on, rules see where they lead. It is off at
  first, because it asks the shortening service.
- Commands for scripts and launchers, such as betterlink open, and addresses that start
  with betterlink://.
- Firefox containers can be places for links. This needs the browser extension.

## 0.14.0 (2027-01-01)

- A new name, Betterlink, and a new logo. Your settings, history and default
  browser stay as they are.
- Version 0.8 and older cannot install this one by themselves. Download the setup from
  GitHub once. After that, updates work as before.
- A browser extension for Chrome, Edge, Brave, Vivaldi, Firefox and Zen. Right-click
  a link or page to open it somewhere else, or use its button in the toolbar.
- If you turn it on there, your rules also count for links you click inside a
  browser, for addresses you type and for bookmarks. Alt and a click can show the
  popup.
- The panel of its button shows which rule counts for the website you are on, and
  lets you make, change or delete it right there. It also switches spaces.
- Send several selected tabs or a whole tab group at once, and close them in the
  browser afterwards if you like.
- It can mark pages that belong in another browser, remove tracking such as
  utm_source from addresses, and leave single websites alone.
- The extension comes with the setup, but you add it to your browser yourself. The page on
  GitHub explains how.
- While the settings are open, the preview that the taskbar shows of them has
  buttons to turn Betterlink on and off and to switch spaces.
- The icon in the notification area has the colour of the space that is on, and
  is grey while Betterlink is paused.
- The button for spaces in the sidebar opens up into a list of the others.
- Click the page you are on once more to hide or show the labels of the sidebar.
  Its icons now move.
- New names of spaces have 3 to 10 letters and numbers, and there is room for
  seven spaces.
- The setup for new users asks for the name of the first space and can add more.
- Any space can be deleted, also the first one, as long as one is left.
- A new rule works as soon as you add it, without saving. If you already have one
  for the same links, Betterlink tells you and shows it.
- The number of a rule in the history stays right when you move rules. Select it
  to go to the rule.
- The window for uninstalling looks like the rest of Betterlink.

## 0.8.0 (2026-12-31)

- Spaces, such as Work or Gaming. Each has its own browsers, apps, default
  browser, popup, rules and history, and its own name, icon and colour. What you
  have now becomes the first space.
- Switch spaces at the bottom of the sidebar, from the icon in the notification
  area, by schedule, or with a key that you can set under General. A space you
  switch to by hand stays on until a space is next scheduled to start or end.
- Suggested rules: when you keep picking the same browser for a website or an
  app, the Rules page offers to do it for you.
- Rules can have a schedule: certain days and times, and a first and last day.
- A rule can always open a website in a private window. Those links are left out
  of the history.
- A rule can block a website. You can still choose to open the link.
- Copy a link in any program and press Ctrl+Alt+G to choose where it opens. You
  can change the key or turn it off under **Popup**.
- "Open last link somewhere else" in the menu of the icon in the notification
  area, for when a link went to the wrong place.
- QR in the popup shows the link as a code to scan with your phone.
- Setup asks in its own look before you leave it. Pressing Enter on its Cancel
  button no longer installs.
- About has a link to the project on GitHub.

## 0.4.0 (2026-12-29)

- Rules are easier to make: choose a website or an app, pick from the ones you
  used lately, and read in plain words what the rule will do.
- Paste a link on the Rules page to see where it opens, and make a rule for it
  right there.
- The history shows which rule opened a link. Select it to see the rule.
- The icon in the notification area has no background and suits light and dark
  taskbars. The logo is now green.
- The search boxes are taller.
- The setup window looks like the rest of the app.

## 0.3.1 (2026-12-28)

The first public version.

- Opens each link in the right browser, profile or app, by rules for websites
  and for the app you click in.
- A popup to pick by hand. It can also copy a link, open it in a private window
  and remember your choice.
- Installed web apps and apps such as Steam and Spotify can open their own
  links.
- Skips redirect pages and removes tracking from links, if you like.
- A history you can search and delete by day.
- Settings can be exported and imported on another computer.
- Finds new versions by itself and only installs those signed with our
  own key.
