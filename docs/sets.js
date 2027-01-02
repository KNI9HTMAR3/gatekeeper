// Ready rules for different people. Each set also gives the diagram at the top fitting links, in the order of its apps.
(() => {
  const site = (match, to) => ({ kind: 'site', match, to });
  const app = (match, to) => ({ kind: 'app', match, to });
  const SETS = {
    work: {
      rules: [site('atlassian.net', 'work'), app('Teams', 'work'), site('youtube.com', 'personal'), site('spotify.com', 'spotify'), site('paypal.com', 'private')],
      tries: [['acme.atlassian.net/WEB-218'], ['docs.google.com', 'Teams'], ['youtube.com/@nasa'], ['paypal.com']],
      links: ['acme.atlassian.net/WEB-218', 'youtube.com/@nasa', 'docs.google.com/document', 'github.com/kni9htmar3/betterlink', 'paypal.com/activity'],
    },
    gaming: {
      rules: [site('steampowered.com', 'steam'), site('steamcommunity.com', 'steam'), site('twitch.tv', 'personal'), app('Discord', 'brave'), site('reddit.com', 'private')],
      tries: [['store.steampowered.com'], ['twitch.tv/directory'], ['youtube.com', 'Discord'], ['reddit.com/r/gaming']],
      links: ['store.steampowered.com/app/620', 'youtube.com/@Portal', 'twitch.tv/directory', 'github.com/godotengine', 'reddit.com/r/gaming'],
    },
    developer: {
      rules: [site('localhost', 'brave'), site('github.com', 'work'), site('figma.com', 'personal'), app('VS Code', 'personal'), site('vercel.app', 'private')],
      tries: [['localhost:3000'], ['github.com/kni9htmar3/betterlink'], ['nodejs.org', 'VS Code'], ['acme-preview.vercel.app']],
      links: ['github.com/kni9htmar3/betterlink', 'acme-preview.vercel.app', 'figma.com/design', 'localhost:3000', 'developer.mozilla.org'],
    },
  };

  const buttons = [...document.querySelectorAll('.sets button')];
  const tries = [...document.querySelectorAll('.try button')];
  const between = document.querySelector('.try').dataset.between;
  const sources = [...document.querySelectorAll('.from button')];
  const readTry = (button) => ({ url: button.dataset.url, app: button.dataset.app, text: button.textContent });
  // What the page starts with is a set as well.
  const sets = {
    mixed: { rules: rulesPage.rules(), tries: tries.map(readTry), links: sources.map((source) => source.dataset.link) },
    ...Object.fromEntries(
      Object.entries(SETS).map(([name, set]) => [
        name,
        { ...set, tries: set.tries.map(([url, from = '']) => ({ url, app: from, text: from ? between.replace('%1', url).replace('%2', from) : url })) },
      ]),
    ),
  };

  function load(picked) {
    const { rules, tries: examples, links } = sets[picked.dataset.set];
    for (const button of buttons) button.setAttribute('aria-pressed', `${button === picked}`);
    examples.forEach(({ url, app: from, text }, index) => {
      Object.assign(tries[index].dataset, { url, app: from });
      tries[index].textContent = text;
    });
    sources.forEach((source, index) => Object.assign(source.dataset, { link: links[index] }));
    rulesPage.load(rules, examples[0], picked.dataset.set === 'mixed');
  }

  for (const button of buttons) button.addEventListener('click', () => load(button));
})();
