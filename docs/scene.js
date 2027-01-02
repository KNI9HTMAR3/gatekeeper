// The scene under "See it on Windows": one pointer adds a rule, clicks a link and then chooses in the popup.
// Each step says what the pieces show (see scene.css), where the pointer is, what it does, and for how long.
(() => {
  const ACTS = [
    [
      ['', '.new', '', 1000],
      ['', '.new', 'click', 550],
      ['form', '.type', '', 750],
      ['form typed', '.type', '', 1150],
      ['form typed', '.choice', '', 750],
      ['form typed chosen', '.choice', 'click', 550],
      ['form typed chosen', '.confirm', '', 650],
      ['form typed chosen', '.confirm', 'click', 450],
      ['added', '.confirm', '', 1900],
    ],
    [
      ['added', '.to-code', '', 1100],
      ['added', '.to-code', 'click', 650],
      ['added routed', '.to-code', '', 800],
      ['added routed code', '.to-code', '', 2600],
    ],
    [
      ['added code', '.to-game', '', 1100],
      ['added code', '.to-game', 'hold', 1000],
      ['added code asking', '.to-game', '', 1300],
      ['added code asking picked', '.to-game', 'press', 1000],
      ['added code game', '.to-game', '', 2800],
    ],
  ];
  const EDGE = 12;

  const scene = document.querySelector('.scene');
  const [desk, hand, popup, pause] = ['.desk', '.hand', '.quick', '.pause'].map((selector) => scene.querySelector(selector));
  const buttons = [...scene.querySelectorAll('[data-act]')];
  const isCalm = matchMedia('(prefers-reduced-motion: reduce)');
  let current = 0;
  let run = 0;
  let isSeen = false;
  let isPaused = false;
  let target = '.new';

  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

  /** Puts the pointer on its target, and the popup next to the pointer as in Windows. */
  function aim() {
    const box = desk.getBoundingClientRect();
    const to = desk.querySelector(target).getBoundingClientRect();
    const x = to.left - box.left + to.width * 0.55;
    const y = to.top - box.top + to.height * 0.6;
    hand.style.transform = `translate(${x}px, ${y}px)`;
    if (target !== '.to-game') return;
    const left = Math.min(x, box.width - popup.offsetWidth - EDGE);
    popup.style.transform = `translate(${Math.max(EDGE, left)}px, ${y + 24}px)`;
  }

  function show([pieces, place, action]) {
    desk.dataset.on = pieces;
    target = place;
    hand.classList.toggle('down', action !== '');
    hand.querySelector('b').textContent = action ? scene.dataset[action] : '';
    aim();
  }

  function mark(index) {
    const time = ACTS[index].reduce((sum, step) => sum + step[3], 0);
    scene.style.setProperty('--time', `${time}ms`);
    scene.classList.remove('playing');
    buttons.forEach((button, at) => button.setAttribute('aria-pressed', `${at === index}`));
    // Read once, so that the progress line starts from nothing again.
    scene.getBoundingClientRect();
  }

  /** Plays one part and then the next, until something else takes over. */
  async function play(index) {
    const mine = ++run;
    current = index;
    mark(index);
    if (isCalm.matches) {
      show(ACTS[index].at(-1));
      return;
    }
    scene.classList.add('playing');
    for (const step of ACTS[index]) {
      show(step);
      await wait(step[3]);
      if (mine !== run) return;
    }
    play((index + 1) % ACTS.length);
  }

  function stop() {
    run += 1;
    scene.classList.remove('playing');
  }

  function setPaused(value) {
    isPaused = value;
    pause.setAttribute('aria-pressed', `${value}`);
  }

  buttons.forEach((button, index) =>
    button.addEventListener('click', () => {
      setPaused(false);
      play(index);
    }),
  );
  pause.hidden = isCalm.matches;
  pause.addEventListener('click', () => {
    setPaused(!isPaused);
    if (isPaused) stop();
    else play(current);
  });
  new ResizeObserver(aim).observe(desk);
  new IntersectionObserver(
    ([entry]) => {
      if (entry.isIntersecting === isSeen) return;
      isSeen = entry.isIntersecting;
      if (isSeen && !isPaused) play(current);
      else stop();
    },
    { threshold: 0.35 },
  ).observe(desk);
})();
