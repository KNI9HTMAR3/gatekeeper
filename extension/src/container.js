// Firefox opens this page for a link that belongs in a container. The address has
// only a ticket, which Betterlink exchanges for the link once.
translatePage();
const ticket = (new URLSearchParams(location.search).get('link') ?? '').replace(/^ext\+betterlink:/i, '');

api.runtime.sendMessage({ type: 'claim', ticket }).then(
  // Otherwise this tab is being replaced already.
  (answer) => (document.querySelector('p').hidden = !answer?.error),
  () => (document.querySelector('p').hidden = false),
);
