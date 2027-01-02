// Talks to Betterlink through betterlink-bridge.exe, which the browser starts.
const BRIDGE = 'app.betterlink.bridge';
/** Without anything to check, the bridge need not keep running. */
const IDLE_MS = 20_000;

let port = null;
let lastId = 0;
let idleTimer;
const waiting = new Map();

function disconnected(from) {
  // Chromium complains when nobody looks at this.
  const reason = api.runtime.lastError?.message ?? from.error?.message;
  if (reason) console.warn(`Betterlink: ${reason}`);
  if (port !== from) return;
  port = null;
  for (const { reject } of waiting.values()) reject(new Error('missing'));
  waiting.clear();
}

function connect() {
  if (port) return port;
  const opened = api.runtime.connectNative(BRIDGE);
  opened.onDisconnect.addListener(disconnected);
  opened.onMessage.addListener(({ id, value, error }) => {
    const asked = waiting.get(id);
    waiting.delete(id);
    if (error) asked?.reject(new Error(error));
    else asked?.resolve(value);
  });
  port = opened;
  return opened;
}

function rest(isNeeded) {
  clearTimeout(idleTimer);
  if (isNeeded) return;
  idleTimer = setTimeout(() => {
    if (waiting.size) return rest(false);
    port?.disconnect();
    port = null;
  }, IDLE_MS);
}

/** Ask Betterlink. Fails with `missing` if it cannot be reached. */
async function ask(message) {
  const { here, auto, typed, hint } = await settings();
  const id = ++lastId;
  const answer = new Promise((resolve, reject) => {
    waiting.set(id, { resolve, reject });
    connect().postMessage({ ...message, id, here });
  });
  rest(auto || typed || hint);
  return answer.finally(() => waiting.delete(id));
}

/** Whether it opened. `false` if there is a popup now, which may open nothing. */
async function open(url, wish) {
  if (!isWeb(url)) throw new Error(t('Only web pages can be opened somewhere else.'));
  const { clean } = await settings();
  return ask({ type: 'open', url, wish, clean });
}
