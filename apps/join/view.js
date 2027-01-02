// The invitation as it is seen. The page shows it, and Fogat too while its
// owner designs it. Texts are always texts, never HTML.
import { bedrockLink, bedrockParts, canPack, fileName, inks, lookUp, makePack, onColor, orbiontLink, SCENES } from './invite.js';

const ORBIONT = 'https://github.com/XeroHost/orbiont/releases/latest';
const FOGAT = 'https://github.com/raimondarias/fogat';

/** An element with its children. */
export function el(tag, options = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(options)) {
    if (key.startsWith('on')) node.addEventListener(key.slice(2), value);
    else if (value !== null && value !== undefined && value !== false) node.setAttribute(key, value === true ? '' : value);
  }
  node.append(...children.filter((child) => child !== null && child !== undefined && child !== false));
  return node;
}

export const translator =
  (words) =>
  (key, values = {}) =>
    (words[key] ?? key).replace(/\{(\w+)\}/g, (whole, name) => values[name] ?? whole);

/** Always there, whatever the design says. */
const foot = (t) => el('footer', {}, el('p', {}, t('note')), el('a', { href: FOGAT, rel: 'noreferrer' }, t('madeWith')));

/** A value to be copied. */
function field(t, label, value) {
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
function modsStep(t, invitation, find) {
  const { kind, version, loader } = invitation;
  const body = el('div', {}, el('p', { class: 'soft' }, t('making')));
  const load = async () => {
    body.replaceChildren(el('p', { class: 'soft' }, t('making')));
    try {
      const { mods, gone } = invitation.mods.length ? await find(invitation.mods) : { mods: [], gone: 0 };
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
function orbiontBox(t, invitation, said) {
  const link = orbiontLink(invitation, said);
  return (
    link &&
    el(
      'section',
      { class: 'card orbiont' },
      el('h2', {}, t('orbiontTitle')),
      el('p', {}, t('orbiontText')),
      el('div', { class: 'actions' }, el('a', { class: 'button main', href: link }, t('orbiontOpen')), el('a', { class: 'button', href: ORBIONT, target: '_blank', rel: 'noreferrer' }, t('orbiontGet'))),
    )
  );
}

function joinStep(t, { name, java, bedrock }) {
  const parts = [];
  if (java) parts.push(bedrock && el('h3', {}, t('java')), el('p', {}, t('joinJava')), field(t, t('address'), java));
  if (bedrock) {
    const { host, port } = bedrockParts(bedrock);
    parts.push(
      java && el('h3', {}, t('bedrock')),
      el('p', {}, t('joinBedrock')),
      field(t, t('address'), host),
      field(t, t('port'), port),
      el('a', { class: 'button', href: bedrockLink(name, bedrock) }, t('openBedrock')),
    );
  }
  return el('li', {}, el('h2', {}, t('joinTitle')), ...parts);
}

function join({ t, invitation, said, find }) {
  const { version, java, mods, others } = invitation;
  const modded = mods.length > 0 || others.length > 0;
  const orbiont = orbiontBox(t, invitation, said);
  return el(
    'div',
    { class: 'join' },
    orbiont,
    orbiont && el('h2', { class: 'by-hand' }, t('byHand')),
    el(
      'ol',
      { class: 'steps' },
      modded && modsStep(t, invitation, find),
      !modded && java && el('li', {}, el('h2', {}, t('versionTitle', { version })), el('p', {}, t('versionText'))),
      joinStep(t, invitation),
    ),
  );
}

const card = (title, ...children) => el('section', { class: 'card' }, title && el('h2', { dir: 'auto' }, title), ...children);
const paragraph = (text) => el('p', { class: 'written', dir: 'auto' }, text);

const blocks = {
  join: (_, all) => join(all),
  players({ title }, { t, invitation: { players } }) {
    if (!players) return null;
    const count = players.most === null ? `${players.online}` : `${players.online} / ${players.most}`;
    return el('section', { class: 'card players', 'aria-live': 'polite' }, el('span', { class: 'dot' }), el('span', { class: 'what', dir: 'auto' }, title || t('players')), el('span', { class: 'count', dir: 'ltr' }, count));
  },
  map({ title }, { t, invitation }) {
    if (!invitation.map) return null;
    const box = card(title || t('mapTitle'));
    const show = el('button', { class: 'main' }, t('mapShow'));
    // It is heavy, and comes from the owner's PC: only when it is asked for.
    show.addEventListener('click', () => show.replaceWith(el('iframe', { class: 'map', src: '/map/', title: title || t('mapTitle') })));
    box.append(show, ' ', el('a', { class: 'button', href: '/map/', target: '_blank' }, t('mapOpen')));
    return box;
  },
  text: ({ title, text }) => (title || text) && card(title, text && paragraph(text)),
  rules: ({ title, items }, { t }) => items.length > 0 && card(title || t('rulesTitle'), el('ol', { class: 'rules' }, ...items.map((one) => el('li', {}, el('bdi', {}, one))))),
  gallery: ({ title, images }, { t, picture }) =>
    images.length > 0 &&
    card(
      title,
      el('div', { class: 'gallery' }, ...images.map((one, i) => el('a', { href: picture(one), target: '_blank' }, el('img', { src: picture(one), loading: 'lazy', alt: t('picture', { number: i + 1 }) })))),
    ),
  // Where each one goes is always in sight.
  links: ({ title, links }) =>
    links.length > 0 &&
    card(
      title,
      el('div', { class: 'links' }, ...links.map(({ label, url, host }) => el('a', { class: 'button link', href: url, target: '_blank', rel: 'noreferrer nofollow ugc' }, el('bdi', {}, label), label !== host && el('small', { dir: 'ltr' }, host)))),
    ),
  faq: ({ title, items }, { t }) =>
    items.length > 0 && card(title || t('faqTitle'), ...items.map(({ question, answer }) => el('details', {}, el('summary', { dir: 'auto' }, question), answer && paragraph(answer)))),
};

function paint(root, design, picture) {
  root.className = 'invite';
  root.removeAttribute('style');
  if (!design) return;
  root.classList.add('designed', `font-${design.font}`, `corners-${design.corners}`);
  if (design.centered) root.classList.add('centered');
  const set = (prefix, colors) => {
    for (const [key, value] of Object.entries(colors)) root.style.setProperty(`--${prefix}${key}`, value);
  };
  set('', { back: design.background, card: design.card, brand: design.accent, 'on-brand': onColor(design.accent), ...inks(design.background, design.accent) });
  set('card-', inks(design.card, design.accent));
  root.style.colorScheme = onColor(design.background) === '#ffffff' ? 'dark' : 'light';
  if (design.backdrop) {
    root.classList.add('with-backdrop');
    if (SCENES.includes(design.backdrop)) root.classList.add('scene-backdrop');
    root.style.setProperty('--backdrop', `url("${picture(design.backdrop)}")`);
  }
}

const art = (raw, picture) => el('img', { src: picture(raw), alt: '', class: SCENES.includes(raw) ? 'banner scene' : 'banner' });

/**
 * Draws it inside `root`. `said` is what Orbiont needs to open it, `picture`
 * gives the address of a picture and `find` looks for the mods.
 */
export function showInvitation(root, { t, invitation, said, picture, find = lookUp }) {
  const { name, kind, version, design } = invitation;
  const title = design?.title || (name ? t('title', { name }) : t('untitled'));
  paint(root, design, picture);
  const all = { t, invitation, said, picture, find };
  root.replaceChildren(
    ...[
      design?.banner && art(design.banner, picture),
      el(
        'main',
        {},
        el(
          'header',
          {},
          design?.logo && el('img', { class: 'logo', src: picture(design.logo), alt: '' }),
          el('h1', { dir: 'auto' }, title),
          el('p', { class: 'lead' }, ['Bedrock', 'Endstone', 'Altay', 'Chorus'].includes(kind) ? t('aboutBedrock', { version }) : t('about', { kind, version })),
          design?.intro && paragraph(design.intro),
        ),
        ...(design?.blocks ?? [{ kind: 'join' }]).map((one) => blocks[one.kind]?.(one, all)),
      ),
      foot(t),
    ].filter(Boolean),
  );
  return title;
}

export function showMessage(root, t, { title, text, retry }) {
  paint(root, null);
  root.replaceChildren(
    el('main', { 'aria-live': 'polite' }, title && el('h1', {}, t(title)), el('p', { class: 'lead' }, t(text)), retry && el('button', { class: 'main', onclick: retry }, t('retry'))),
    foot(t),
  );
}
