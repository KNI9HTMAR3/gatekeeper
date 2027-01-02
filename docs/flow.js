// The diagram at the top tells one link's way in three steps: app, rule, browser.
// It follows the rules on the page below it, which visitors can change.
(() => {
  const STEP_MS = 750;
  // The app whose link no rule fits at first.
  const FREE = 2;
  // Same order as the lists in the page. The card covers 408 to 792.
  const WAYS_IN = [
    'M110 40H166Q180 40 190 50L300 160Q310 170 324 170H408',
    'M245 105L300 160Q310 170 324 170H408',
    'M180 170H408',
    'M245 235L300 180Q310 170 324 170H408',
    'M110 300H166Q180 300 190 290L300 180Q310 170 324 170H408',
  ];
  const WAYS_OUT = [
    'M792 170H900Q920 170 920 150V60Q920 40 940 40H1000',
    'M792 170H900Q920 170 920 150V147Q920 127 940 127H1000',
    'M792 170H900Q920 170 920 190V193Q920 213 940 213H1000',
    'M792 170H900Q920 170 920 190V280Q920 300 940 300H1000',
  ];

  const flow = document.querySelector('.flow');
  const find = (selector) => flow.querySelector(selector);
  const sources = [...flow.querySelectorAll('.from button')];
  const targets = [...flow.querySelectorAll('.to li')];
  const note = document.querySelector('.changed');
  const isCalm = matchMedia('(prefers-reduced-motion: reduce)');
  let current = 0;
  let run = 0;
  let isSeen = false;
  let waiting = 0;

  const pause = () => new Promise((resolve) => setTimeout(resolve, isCalm.matches ? 0 : STEP_MS));

  const say = (name, ...words) => words.reduce((text, word, index) => text.replace(`%${index + 1}`, word), flow.dataset[name]);

  /** Where the link of a source goes with the rules as they are now. */
  function wayOf(source) {
    const app = source.textContent.trim();
    const row = rulesPage.find(source.dataset.link, app);
    const isPrivate = row?.dataset.to === 'private';
    // The same browser, with and without a private window.
    const to = { brave: 'private' }[row?.dataset.to] ?? row?.dataset.to ?? 'personal';
    return { app, link: source.dataset.link, kind: row?.dataset.kind ?? 'none', match: row?.dataset.match ?? '', isPrivate, target: targets.find((item) => item.dataset.id === to) };
  }

  function fillCard({ app, link, kind, match, target }) {
    find('.app').textContent = say('from', app);
    find('.link').textContent = link;
    find('.if').textContent = say(kind);
    find('.match').textContent = match;
    find('.match').hidden = !match;
    find('.goal').replaceChildren(target.querySelector('img').cloneNode(), target.querySelector('strong').textContent);
  }

  function summary({ kind, match, isPrivate, target }) {
    if (kind === 'none') return say('usual');
    return say(isPrivate ? 'private' : 'opens', match, target.querySelector('strong').textContent);
  }

  /** Another link that is picked meanwhile takes over. */
  async function follow(index) {
    const mine = ++run;
    current = index;
    const source = sources[index];
    const way = wayOf(source);
    const { target } = way;
    for (const button of sources) button.setAttribute('aria-pressed', `${button === source}`);
    for (const item of targets) item.classList.remove('on');
    find('.why').textContent = '';
    find('.way-in').setAttribute('d', WAYS_IN[index]);
    find('.way-out').setAttribute('d', WAYS_OUT[targets.indexOf(target)]);
    fillCard(way);
    const small = target.querySelector('small');
    if (small.dataset.plain) {
      small.dataset.private ??= small.textContent;
      small.textContent = way.isPrivate || way.kind === 'none' ? small.dataset.private : small.dataset.plain;
    }
    flow.dataset.step = '0';
    // Read once, so that the lines start from nothing again.
    flow.getBoundingClientRect();
    for (const step of ['1', '2', '3']) {
      flow.dataset.step = step;
      await pause();
      if (mine !== run) return;
    }
    target.classList.add('on');
    find('.why').textContent = summary(way);
  }

  sources.forEach((source, index) => source.addEventListener('click', () => follow(index)));
  find('.next').addEventListener('click', () => follow((current + 1) % sources.length));

  /** Plays a changed rule once the diagram is seen again. */
  function replay(index) {
    waiting = index;
    if (note) note.hidden = false;
    if (isSeen) start();
  }

  function start() {
    const index = waiting;
    waiting = -1;
    follow(index);
  }

  const places = () => sources.map((source) => {
    const { target, match, isPrivate } = wayOf(source);
    return [target.dataset.id, match, isPrivate].join();
  });
  let known = places();
  rulesPage.onChange((added, isOther) => {
    // A new rule gets a link of its own, in place of the one that no rule fits.
    if (added) sources[FREE].dataset.link = added;
    const now = places();
    const changed = now.findIndex((place, index) => place !== known[index]);
    known = now;
    if (isOther) replay(0);
    else if (added || changed >= 0) replay(added ? FREE : changed);
  });

  fillCard(wayOf(sources[0]));
  // Starts once it can be seen, which on a phone is after scrolling.
  new IntersectionObserver(
    ([entry]) => {
      isSeen = entry.isIntersecting;
      if (isSeen && waiting >= 0) start();
    },
    { threshold: 0.3 },
  ).observe(flow);
})();
