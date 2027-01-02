// The guides. Words in <strong> are buttons and pages of the app, which is in English.
const START = '<a href="[[to:]]#start">Download Betterlink</a>, run the setup and choose it as the default for HTTP and HTTPS in Windows Settings.';

export const GUIDES = [
  {
    slug: 'open-teams-links-in-chrome',
    title: 'Open Teams and Outlook links in Chrome',
    description: 'Teams and Outlook open links in Edge at first. Two changes send them to Chrome or any other browser on Windows.',
    lead: 'Teams and Outlook have their own setting for links and use Edge at first. Change that, then let a rule choose the browser.',
    rule: { kind: 'app', match: 'Teams', icon: 'chrome', name: 'Chrome' },
    steps: [
      'In Teams, open Settings, then Files and links, and let links open in your default browser.',
      'Outlook has the same setting. In classic Outlook it is under File, Options, Advanced.',
      START,
      'Open <strong>Rules</strong>, select <strong>Add rule</strong> and then <strong>App</strong>, and pick Teams.',
      'Choose Chrome or one of its profiles, and select <strong>Add rule</strong>.',
    ],
    notes: [
      ['The setting is missing', 'Your company may have set it for everyone. Ask your IT department.'],
      ['Some links should open elsewhere', 'Add a rule for that website too. New rules go to the top of the list, and the top one decides.'],
    ],
  },
  {
    slug: 'open-links-in-a-chrome-profile',
    title: 'Open links in a certain Chrome profile',
    description: 'Betterlink opens each link in the browser profile you choose, in Chrome, Edge, Brave, Firefox and more on Windows.',
    lead: 'In Windows you can choose Chrome, but not a profile. Betterlink treats each profile as a browser of its own.',
    rule: { kind: 'site', match: 'atlassian.net', icon: 'chrome', name: 'Chrome Work' },
    steps: [
      START,
      'Open <strong>Browsers</strong> and select <strong>Find installed</strong>. Betterlink lists your profiles by name.',
      'Open <strong>Rules</strong>, select <strong>Add rule</strong> and type a website, such as atlassian.net.',
      'Choose the profile under <strong>Where should they open?</strong> and select <strong>Add rule</strong>.',
    ],
    notes: [
      ['Try it first', 'Paste a link at the top of the Rules page. Betterlink shows where it opens, and why.'],
      ['Several Google accounts', 'Give each account its own Chrome profile. A rule for docs.google.com then always opens the right account.'],
    ],
  },
  {
    slug: 'open-links-from-one-app',
    title: 'Open links from one app in another browser',
    description: 'Send every link you click in Discord, Slack or another Windows app to the browser you choose, and leave all other links as they are.',
    lead: 'Windows has one default browser for all apps. With Betterlink, links from Discord can open in one browser and links from Slack in another.',
    rule: { kind: 'app', match: 'Discord', icon: 'brave', name: 'Brave' },
    steps: [
      START,
      'Open <strong>Rules</strong>, select <strong>Add rule</strong> and then <strong>App</strong>.',
      'Pick the app from the list, or type its file name, such as Slack.exe.',
      'Choose the browser and select <strong>Add rule</strong>.',
    ],
    notes: [
      ['Only one website from that app', 'Add a rule for the website instead, and select <strong>Only from a certain app…</strong>'],
      ['Links inside a browser', 'Windows does not tell Betterlink about links you click inside a browser. <a href="[[to:]]#extension">The browser extension</a> covers those.'],
    ],
  },
  {
    slug: 'choose-a-browser-for-each-link',
    title: 'Choose a browser each time you click a link',
    description: 'Show a small popup when you click a link in Windows, and pick the browser, profile or app with one key.',
    lead: 'Sometimes no rule fits. Then a small popup next to the cursor can ask where the link should go.',
    steps: [
      START,
      'Hold <kbd>Shift</kbd> while you click a link, and press the key of the browser you want.',
      'To be asked for every link, open <strong>General</strong> and choose <strong>Ask</strong> next to <strong>On click</strong>.',
      'To be asked for one website only, add a rule for it and choose <strong>Ask every time</strong>.',
    ],
    notes: [['Remember a choice', 'Select <strong>this site</strong> or <strong>this app</strong> in the popup before you pick. Betterlink then makes the rule for you.']],
  },
  {
    slug: 'open-steam-links-in-the-app',
    title: 'Open Steam and Spotify links in their apps',
    description: 'Open Steam store pages and Spotify links in the desktop app instead of a browser tab on Windows.',
    lead: 'Store pages and playlists often open in a browser, where you may have to sign in again. Betterlink can hand them to the app.',
    rule: { kind: 'site', match: 'steampowered.com', icon: 'steam', name: 'Steam' },
    steps: [
      START,
      'Open <strong>Apps</strong> and select <strong>Find installed</strong>. Betterlink finds Steam, Spotify and other apps it knows.',
      'Choose <strong>Always open</strong> for the app, or <strong>Offer in popup</strong> to decide each time.',
    ],
    notes: [['Websites as apps', 'Betterlink also finds websites that you installed as an app from your browser, such as YouTube.']],
  },
  {
    slug: 'always-open-a-website-in-private',
    title: 'Always open a website in a private window',
    description: 'Links to the websites you choose open in a private or incognito window by themselves on Windows.',
    lead: 'Some links should not end up in your browser history. A rule can open them in a private window every time.',
    rule: { kind: 'site', match: 'reddit.com', icon: 'brave', name: 'Brave', isPrivate: true },
    steps: [
      START,
      'Open <strong>Rules</strong>, select <strong>Add rule</strong> and type the website, such as reddit.com.',
      'Choose a browser and turn on <strong>Always in a private window</strong>. Then select <strong>Add rule</strong>.',
    ],
    notes: [
      ['The history of Betterlink', 'These links are left out of it too.'],
      ['Only once', 'Hold <kbd>Shift</kbd> while you click the link. Press <kbd>Ctrl</kbd> <kbd>P</kbd> in the popup and pick a browser.'],
    ],
  },
];

const mark = (text) => `{{${text}}}`;

function picture({ kind, match, icon, name, isPrivate }) {
  const where = `<img src="[[root]]img/apps/${icon}.webp" alt="" width="18" height="18">${name}`;
  return `    <dl class="recipe">
      <div><dt>${mark(kind === 'app' ? 'If the app is' : 'If the website is')}</dt><dd>${match}</dd></div>
      <div><dt>${mark('open it in')}</dt><dd>${where}</dd>${isPrivate ? `<dd class="extra">${mark('In a private window')}</dd>` : ''}</div>
    </dl>\n`;
}

export const guidePage = (guide) => ({
  path: `guides/${guide.slug}/`,
  slug: guide.slug,
  title: mark(guide.title),
  description: mark(guide.description),
  body: `    <h1>${mark(guide.title)}</h1>
    <p class="intro">${mark(guide.lead)}</p>
${guide.rule ? picture(guide.rule) : ''}    <ol>
${guide.steps.map((step) => `      <li>${mark(step)}</li>\n`).join('')}    </ol>
${guide.notes.map(([title, text]) => `    <h2>${mark(title)}</h2>\n    <p>${mark(text)}</p>\n`).join('')}    [[get]]
    <h2>${mark('More guides')}</h2>
    [[guidelist]]
`,
});
