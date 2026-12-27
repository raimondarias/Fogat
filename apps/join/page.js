import { ask, bedrockLink, bedrockParts, canPack, DOMAIN, fileName, lookUp, makePack, orbiontLink, readLink } from './invite.js';

export const LANGUAGES = ['en', 'es', 'pt', 'fr', 'de', 'it', 'nl', 'sv', 'pl', 'cs', 'ro', 'hu', 'el', 'ru', 'uk', 'tr', 'ar', 'id', 'vi', 'zh', 'zh-TW', 'ja', 'ko'];
const TRADITIONAL = /^zh-(?:tw|hk|mo|hant)/i;

function language() {
  for (const wanted of navigator.languages ?? [navigator.language]) {
    if (TRADITIONAL.test(wanted)) return 'zh-TW';
    const found = LANGUAGES.find((one) => one === wanted.toLowerCase().split('-')[0]);
    if (found) return found;
  }
  return 'en';
}

const ORBIONT = 'https://github.com/XeroHost/orbiont/releases/latest';

let words = {};
const t = (key, values = {}) => (words[key] ?? key).replace(/\{(\w+)\}/g, (whole, name) => values[name] ?? whole);

/** An element with its children. Texts are always texts, never HTML. */
function el(tag, options = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(options)) {
    if (key.startsWith('on')) node.addEventListener(key.slice(2), value);
    else if (value !== null && value !== false) node.setAttribute(key, value === true ? '' : value);
  }
  node.append(...children.filter((child) => child !== null && child !== undefined && child !== false));
  return node;
}

const page = document.getElementById('page');
function show(...children) {
  page.replaceChildren(...children.filter(Boolean));
  page.setAttribute('aria-busy', 'false');
}

function message(title, text, retry) {
  show(
    el('h1', {}, t(title)),
    el('p', { class: 'lead' }, t(text)),
    retry && el('button', { class: 'main', onclick: start }, t('retry')),
  );
}

/** A value to be copied. */
function field(label, value) {
  const button = el('button', { 'aria-label': `${t('copy')}: ${label}` }, t('copy'));
  const shown = el('code', { dir: 'ltr' }, value);
  let timer;
  button.addEventListener('click', async () => {
    try {
      await navigator.clipboard.writeText(value);
      button.textContent = t('copied');
      clearTimeout(timer);
      timer = setTimeout(() => (button.textContent = t('copy')), 2000);
    } catch {
      getSelection()?.selectAllChildren(shown);
    }
  });
  return el('div', { class: 'field' }, el('span', { class: 'label' }, label), shown, button);
}

function save(blob, name) {
  const url = URL.createObjectURL(blob);
  const link = el('a', { href: url, download: name });
  document.body.append(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 60_000);
}

function modRow({ title, icon }) {
  return el('li', {}, icon ? el('img', { src: icon, alt: '', loading: 'lazy', width: 28, height: 28 }) : el('span', { class: 'blank' }), el('bdi', {}, title));
}

/** Whoever is invited sees at once what to do; the mods arrive later. */
function modsStep(invitation) {
  const { kind, version, loader } = invitation;
  const body = el('div', {}, el('p', { class: 'soft' }, t('making')));
  const load = async () => {
    body.replaceChildren(el('p', { class: 'soft' }, t('making')));
    try {
      const { mods, gone } = invitation.mods.length ? await lookUp(invitation.mods) : { mods: [], gone: 0 };
      const rows = mods.length > 0 && el('details', { open: !canPack(invitation) }, el('summary', {}, t('modList', { count: mods.length })), el('ul', { class: 'mods' }, ...mods.map(modRow)));
      const pack = canPack(invitation)
        ? [
            el('p', {}, t('modsText', { version, kind, loader })),
            el('button', { class: 'main', onclick: () => save(makePack(invitation, mods), fileName(invitation.name)) }, t('download')),
            el('p', { class: 'soft' }, t('openWith')),
          ]
        : [el('p', {}, t('noPack', { kind }))];
      const others = invitation.others.length > 0 && el('div', { class: 'notice' }, el('p', {}, t('others')), el('ul', {}, ...invitation.others.map((name) => el('li', {}, el('bdi', {}, name)))));
      body.replaceChildren(...[...pack, gone > 0 && el('p', { class: 'notice' }, t('gone')), others, rows].filter(Boolean));
    } catch {
      body.replaceChildren(el('p', { class: 'notice' }, t('modsFailed')), el('button', { onclick: load }, t('retry')));
    }
  };
  void load();
  return el('li', {}, el('h2', {}, t('modsTitle')), body);
}

/** The launcher that does every step by itself. */
function orbiontBox(invitation) {
  const link = orbiontLink(invitation, location.hash);
  return (
    link &&
    el(
      'section',
      { class: 'orbiont' },
      el('h2', {}, t('orbiontTitle')),
      el('p', {}, t('orbiontText')),
      el('div', { class: 'actions' }, el('a', { class: 'button main', href: link }, t('orbiontOpen')), el('a', { class: 'button', href: ORBIONT, target: '_blank', rel: 'noreferrer' }, t('orbiontGet'))),
    )
  );
}

function joinStep({ name, java, bedrock }) {
  const parts = [];
  if (java) {
    parts.push(bedrock && el('h3', {}, t('java')), el('p', {}, t('joinJava')), field(t('address'), java));
  }
  if (bedrock) {
    const { host, port } = bedrockParts(bedrock);
    parts.push(
      java && el('h3', {}, t('bedrock')),
      el('p', {}, t('joinBedrock')),
      field(t('address'), host),
      field(t('port'), port),
      el('a', { class: 'button', href: bedrockLink(name, bedrock) }, t('openBedrock')),
    );
  }
  return el('li', {}, el('h2', {}, t('joinTitle')), ...parts);
}

function invited(invitation) {
  const { name, kind, version, java, mods, others } = invitation;
  document.title = name ? t('title', { name }) : t('untitled');
  const modded = mods.length > 0 || others.length > 0;
  const orbiont = orbiontBox(invitation);
  show(
    el('h1', { dir: 'auto' }, document.title),
    el('p', { class: 'lead' }, kind === 'Bedrock' ? t('aboutBedrock', { version }) : t('about', { kind, version })),
    orbiont,
    orbiont && el('h2', { class: 'by-hand' }, t('byHand')),
    el(
      'ol',
      { class: 'steps' },
      modded && modsStep(invitation),
      !modded && java && el('li', {}, el('h2', {}, t('versionTitle', { version })), el('p', {}, t('versionText'))),
      joinStep(invitation),
    ),
  );
}

async function start() {
  show(el('p', { class: 'lead' }, t('loading')));
  page.setAttribute('aria-busy', 'true');
  const link = readLink(location.hash);
  if (!link) return message('badTitle', 'badText');
  if (link.invitation) return invited(link.invitation);
  try {
    const invitation = await ask(link.name);
    if (!invitation) return message('offTitle', 'offText', true);
    // Whatever the PC says, the address is the one of the link.
    const own = `${link.name}.${DOMAIN}`;
    invited({ ...invitation, java: invitation.java && own, bedrock: invitation.bedrock && `${own}:19132` });
  } catch {
    message('failedTitle', 'failedText', true);
  }
}

const chosen = language();
const read = async (one) => (await fetch(`/locales/${one}.json`)).json();
words = await read(chosen).catch(() => read('en'));
document.documentElement.lang = chosen;
document.documentElement.dir = chosen === 'ar' ? 'rtl' : 'ltr';
document.getElementById('foot').replaceChildren(
  el('p', {}, t('note')),
  el('a', { href: 'https://github.com/raimondarias/fogat', rel: 'noreferrer' }, t('madeWith')),
);
addEventListener('hashchange', start);
void start();
