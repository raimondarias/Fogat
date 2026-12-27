import { ask, DOMAIN, nameOf, readLink, SCENES } from './invite.js';
import { showInvitation, showMessage, translator } from './view.js';

export const LANGUAGES = ['en', 'es', 'pt', 'fr', 'de', 'it', 'nl', 'sv', 'pl', 'cs', 'ro', 'hu', 'el', 'ru', 'uk', 'tr', 'ar', 'id', 'vi', 'zh', 'zh-TW', 'ja', 'ko'];
const TRADITIONAL = /^zh-(?:tw|hk|mo|hant)/i;
/** How often it asks who is playing, while it is being looked at. */
const AGAIN = 30_000;

function language() {
  for (const wanted of navigator.languages ?? [navigator.language]) {
    if (TRADITIONAL.test(wanted)) return 'zh-TW';
    const found = LANGUAGES.find((one) => one === wanted.toLowerCase().split('-')[0]);
    if (found) return found;
  }
  return 'en';
}

const root = document.getElementById('invite');
const own = nameOf(location.hostname);
const picture = (raw) => (SCENES.includes(raw) ? `/scenes/${raw}.png` : `/invite/${raw}`);
let t = translator({});
let timer;

const show = (invitation, said) => (document.title = showInvitation(root, { t, invitation, said, picture }));
/** Whatever the PC says, the address is the one of the page. */
const at = (invitation) => ({ ...invitation, java: invitation.java && `${own}.${DOMAIN}`, bedrock: invitation.bedrock && `${own}.${DOMAIN}:19132` });

/** Only that number changes: the rest stays as whoever reads it has it. */
function followPlayers() {
  clearInterval(timer);
  timer = setInterval(async () => {
    if (document.hidden) return;
    const players = (await ask().catch(() => null))?.players;
    const shown = root.querySelector('.players .count');
    if (players && shown) shown.textContent = players.most === null ? `${players.online}` : `${players.online} / ${players.most}`;
  }, AGAIN);
}

async function start() {
  clearInterval(timer);
  if (!own) {
    const link = readLink(location.hash);
    if (!link) return showMessage(root, t, { title: 'badTitle', text: 'badText' });
    if (link.invitation) return show(link.invitation, location.hash.slice(1));
    // The links that were already shared.
    return location.replace(`https://${link.name}.${DOMAIN}/`);
  }
  showMessage(root, t, { text: 'loading' });
  try {
    const invitation = await ask();
    if (!invitation) return showMessage(root, t, { title: 'offTitle', text: 'offText', retry: start });
    show(at(invitation), own);
    if (invitation.players) followPlayers();
  } catch {
    showMessage(root, t, { title: 'failedTitle', text: 'failedText', retry: start });
  }
}

const chosen = language();
const read = async (one) => (await fetch(`/locales/${one}.json`)).json();
t = translator(await read(chosen).catch(() => read('en')));
document.documentElement.lang = chosen;
document.documentElement.dir = chosen === 'ar' ? 'rtl' : 'ltr';
addEventListener('hashchange', start);
void start();
