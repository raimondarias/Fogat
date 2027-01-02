/**
 * Writes the website: the home page in each language, and the documentation
 * in the languages that have it (DOC_LANGS below).
 *
 *   npm run build:site        # after changing texts.mjs, scenes.ts or this
 *   npm run build:site -- --check   # fails if something was not rebuilt
 */
import { build } from 'esbuild';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { DOCS } from './docs-texts.mjs';
import { LANG_ORDER, TEXTS } from './texts.mjs';

/** Languages whose documentation page exists; the rest link to the English one. */
const DOC_LANGS = LANG_ORDER;

/** The version offered for download: the last one published. */
const VERSION = '0.7.0';
const REPO = 'https://github.com/raimondarias/Fogat';
const EDGE = 'https://github.com/raimondarias/fogat-edge';
const SITE = 'https://fogat.xero.lol/';
const FILES = `${REPO}/releases/download/v${VERSION}-beta/`;

const root = join(dirname(fileURLToPath(import.meta.url)), '../..');
const site = join(root, 'site');
const check = process.argv.includes('--check');
let stale = 0;

function write(path, text) {
  const now = existsSync(path) ? readFileSync(path, 'utf8') : '';
  if (now === text) return;
  stale++;
  console.log(`${check ? 'Not up to date' : 'Written'}: ${path.slice(root.length + 1)}`);
  if (!check) {
    mkdirSync(dirname(path), { recursive: true });
    writeFileSync(path, text);
  }
}

/** Every language must carry every text the English one has. */
function assertComplete() {
  const missing = [];
  const walk = (ref, got, path, lang) => {
    if (Array.isArray(ref)) {
      if (!Array.isArray(got) || got.length !== ref.length) {
        missing.push(`${lang}: ${path}`);
        return;
      }
      ref.forEach((value, i) => walk(value, got[i], `${path}[${i}]`, lang));
    } else if (ref && typeof ref === 'object') {
      for (const key of Object.keys(ref)) walk(ref[key], got?.[key], path ? `${path}.${key}` : key, lang);
    } else if (typeof ref === 'string') {
      if (typeof got !== 'string' || !got.trim()) missing.push(`${lang}: ${path}`);
    } else if (typeof ref !== typeof got) {
      missing.push(`${lang}: ${path}`);
    }
  };
  for (const lang of LANG_ORDER) if (lang !== 'en') walk(TEXTS.en, TEXTS[lang], '', lang);
  for (const lang of DOC_LANGS) if (lang !== 'en') walk(DOCS.en, DOCS[lang], '', lang);
  if (missing.length) throw new Error(`Missing texts:\n${missing.join('\n')}`);
}

/** The app's own icons, without what only its animations use. */
function icon(name, className = 'icon') {
  const svg = readFileSync(join(root, 'packages/assets/icons', `${name}.svg`), 'utf8');
  // Some have their stroke in each line and others once, in the whole drawing.
  const stroke = (svg.match(/<svg[^>]*>/)?.[0].match(/ stroke[a-z-]*="[^"]*"/g) ?? []).join('');
  return svg
    .replace(/<svg[^>]*>/, `<svg class="${className}" viewBox="0 0 24 24" fill="none"${stroke} aria-hidden="true">`)
    .replace(/ (class="huge-icon-part"|pathLength="1"|style="[^"]*")/g, '')
    .replace(/\s*\n\s*/g, '')
    .trim();
}

const ENGINES = [
  ['Paper', 'paper.svg', 'plugins'],
  ['Vanilla', 'vanilla.svg', 'plain'],
  ['Fabric', 'fabric.svg', 'mods'],
  ['Bedrock', 'bedrock.svg', 'bedrock'],
  ['Endstone', 'endstone.svg', 'bedrock'],
  ['Altay', 'altay.svg', 'bedrock'],
  ['Purpur', 'purpur.svg', 'plugins'],
  ['NeoForge', 'neoforge.svg', 'mods'],
  ['Forge', 'forge.svg', 'mods'],
  ['Quilt', 'quilt.svg', 'mods'],
  ['Soulshale', 'soulshale.svg', 'soulshale', 'experimental'],
  ['Horizon', 'horizon.svg', 'horizon', 'experimental'],
  ['Chorus', 'chorus.svg', 'bedrock', 'experimental'],
  ['Leaf', 'leaf.svg', 'plugins'],
  ['Folia', 'folia.svg', 'plugins', 'experimental'],
  ['Spigot', 'spigot.svg', 'plugins'],
  ['Sponge', 'sponge.svg', 'plugins', 'experimental'],
  ['Arclight', 'arclight.svg', 'both', 'experimental'],
];
const DOWNLOADS = {
  windows: `Fogat_${VERSION}_windows_x64-setup.exe`,
  macos: `Fogat_${VERSION}_macos_universal.dmg`,
  deb: `Fogat_${VERSION}_linux_amd64.deb`,
  rpm: `Fogat_${VERSION}_linux_x86_64.rpm`,
  appimage: `Fogat_${VERSION}_linux_x86_64.AppImage`,
  android: `Fogat_${VERSION}_android.apk`,
};

/** Native name (as in the app's selector) and og:locale, per language. */
const LANG_META = {
  en: ['English', 'en_US'],
  es: ['Español', 'es_ES'],
  pt: ['Português (Brasil)', 'pt_BR'],
  fr: ['Français', 'fr_FR'],
  de: ['Deutsch', 'de_DE'],
  it: ['Italiano', 'it_IT'],
  nl: ['Nederlands', 'nl_NL'],
  sv: ['Svenska', 'sv_SE'],
  pl: ['Polski', 'pl_PL'],
  cs: ['Čeština', 'cs_CZ'],
  ro: ['Română', 'ro_RO'],
  hu: ['Magyar', 'hu_HU'],
  el: ['Ελληνικά', 'el_GR'],
  ru: ['Русский', 'ru_RU'],
  uk: ['Українська', 'uk_UA'],
  tr: ['Türkçe', 'tr_TR'],
  ar: ['العربية', 'ar_EG'],
  id: ['Bahasa Indonesia', 'id_ID'],
  vi: ['Tiếng Việt', 'vi_VN'],
  zh: ['简体中文', 'zh_CN'],
  'zh-TW': ['繁體中文（台灣）', 'zh_TW'],
  ja: ['日本語', 'ja_JP'],
  ko: ['한국어', 'ko_KR'],
};

/**
 * Where things are from a page: `up` is the root of the website, `home` the
 * home page in this language ('' in the home page itself) and `here` whether
 * this is the documentation.
 */
function header(t, lang, { up, home, docs }) {
  const at = (id) => `${home}#${t.ids[id]}`;
  // From a documentation page, a language with documentation goes to its
  // own; from anywhere else, each language goes to its home page.
  const urls = (l) => {
    if (l === lang) return './';
    if (docs && DOC_LANGS.includes(l)) return l === 'en' ? `${up}docs/` : `${up}${l}/docs/`;
    return l === 'en' ? up : `${up}${l}/`;
  };
  const flag = (l) => `<img class="flag" src="${up}assets/flags/${l}.svg" alt="" width="24" height="18">`;
  return `<header class="site-header">
    <div class="wrap header-inner">
      <a class="brand" href="${home || './'}"><img src="${up}assets/logo-on-dark.svg" alt="${t.home}" width="70" height="30"></a>
      <button class="nav-toggle" type="button" aria-expanded="false" aria-controls="site-nav"><span class="nav-toggle-bars" aria-hidden="true"></span>${t.menu}</button>
      <nav id="site-nav" class="site-nav" aria-label="${t.navLabel}">
        <ul>
          <li><a href="${at('app')}">${t.nav.app}</a></li>
          <li><a href="${at('engines')}">${t.nav.engines}</a></li>
          <li><a href="${at('phone')}">${t.nav.phone}</a></li>
          <li><a href="${at('security')}">${t.nav.security}</a></li>
          <li><a href="${docs ? './' : DOC_LANGS.includes(lang) ? 'docs/' : `${up}docs/`}"${docs ? ' aria-current="page"' : ''}>${t.nav.docs}</a></li>
          <li><a href="${REPO}">GitHub</a></li>
        </ul>
        <div class="header-actions">
          <div class="lang">
            <button class="lang-btn" type="button" aria-expanded="false" aria-controls="lang-menu">${flag(lang)}${LANG_META[lang][0]}${icon('chevron-down', 'icon small')}</button>
            <div class="lang-menu" id="lang-menu">
              ${LANG_ORDER.map((l) => `<a href="${urls(l)}" lang="${l}" hreflang="${l}"${l === lang ? ' aria-current="true"' : ''}>${flag(l)}${LANG_META[l][0]}</a>`).join('\n              ')}
            </div>
          </div>
          <a class="btn btn-primary" href="${at('download')}">${icon('download')}${t.download}</a>
        </div>
      </nav>
    </div>
  </header>`;
}

function footer(t, lang, { up, home, docs }) {
  const at = (id) => `${home}#${t.ids[id]}`;
  const guide = docs ? './' : DOC_LANGS.includes(lang) ? 'docs/' : `${up}docs/`;
  const docAnchor = (id) => (DOC_LANGS.includes(lang) ? t.docs[id] : TEXTS.en.docs[id]);
  const list = (title, links) => `<div>
          <h2>${title}</h2>
          <ul>
            ${links.map(([href, text]) => `<li><a href="${href}">${text}</a></li>`).join('\n            ')}
          </ul>
        </div>`;
  return `<footer class="site-footer">
    <div class="wrap">
      <div class="footer-grid">
        <div>
          <img src="${up}assets/logo-on-dark.svg" alt="Fogat" width="70" height="30">
          <p>${t.footer.text}</p>
        </div>
        ${list('Fogat', [[at('app'), t.nav.app], [at('engines'), t.nav.engines], [at('download'), t.download], [guide, t.footer.docs], [at('faq'), t.faq.title]])}
        ${list(t.footer.source, [[REPO, t.footer.repo], [`${REPO}/releases`, t.footer.releases], [`${REPO}/issues`, t.footer.issues], [EDGE, 'fogat-edge'], [`${REPO}/blob/main/LICENSE`, t.footer.licence], [`${REPO}/blob/main/THIRD-PARTY.md`, t.footer.third]])}
        ${list('XeroHost', [['https://www.xerohost.net', 'xerohost.net'], ['https://panel.xerohost.net', t.footer.panel], [`${guide}#${docAnchor('hosting')}`, t.footer.hosting], ['https://app.xero.lol', t.footer.phone]])}
      </div>
      <div class="footer-legal">
        ${t.footer.legal.map((line) => `<p>${line}</p>`).join('\n        ')}
      </div>
    </div>
  </footer>`;
}

function page(t, lang) {
  const up = lang === 'en' ? '' : '../';
  const a = `${up}assets/`;
  const where = { up, home: '', docs: false };
  const url = lang === 'en' ? SITE : `${SITE}${lang}/`;
  // Screenshots and the share image only exist in English and Spanish.
  const shotLang = lang === 'en' || lang === 'es' ? lang : 'en';
  // The documentation anchors belong to its own language's page.
  const docT = DOC_LANGS.includes(lang) ? t : TEXTS.en;
  const docsBase = DOC_LANGS.includes(lang) ? 'docs/' : `${up}docs/`;
  const id = t.ids;
  const file = (key) => FILES + DOWNLOADS[key];

  const tabs = t.app.tabs.map(([key, name, label], i) =>
    `<button type="button" role="tab" id="tab-${key}" aria-controls="shot-${key}" aria-selected="${i === 0}"${i ? ' tabindex="-1"' : ''}>${icon(name)}${label}</button>`);
  const shots = t.app.tabs.map(([key, , label, text], i) =>
    `<div role="tabpanel" id="shot-${key}" aria-labelledby="tab-${key}"${i ? ' hidden' : ''}>
            <div class="window"><img src="${a}app/${key}-${shotLang}.webp" alt="${t.app.alt} ${label}" width="1280" height="800"${i ? ' loading="lazy"' : ''}></div>
            <p class="shot-text">${text}</p>
          </div>`);

  const engines = ENGINES.map(([name, image, kind, badge]) => `<li class="engine">
            <canvas class="scene" data-scene="${name}" width="160" height="48" aria-hidden="true"></canvas>
            <div class="engine-body">
              <img src="${a}engines/${image}" alt="" width="32" height="32" loading="lazy">
              <h3>${name}</h3>
              <p>${t.engines.kinds[kind]}</p>
              ${badge ? `<span class="badge">${t.engines[badge]}</span>` : ''}
            </div>
          </li>`);

  const things = (items, next) => items.map(([name, title, text, soon]) => `<li>
            ${icon(name)}
            <h3>${title}${soon ? ` <span class="badge">${next}</span>` : ''}</h3>
            <p>${text}</p>
          </li>`).join('\n          ');

  const rows = Object.keys(t.get.rows).map((key) => {
    const [name, text] = t.get.rows[key];
    const link = key === 'ios'
      ? `<a class="btn" href="https://app.xero.lol" aria-label="${t.get.open}: ${name}">${icon('external')}${t.get.open}</a>`
      : `<a class="btn" href="${file(key)}" aria-label="${t.get.button}: ${name}">${icon('download')}${t.get.button}</a>`;
    return `<li data-os="${key}"><div><h3>${name} <span class="badge yours" hidden>${t.get.yours}</span></h3><p>${text}</p></div>${link}</li>`;
  });

  return `<!doctype html>
<!-- Written by scripts/site/build.mjs: change it there, not here. -->
<html lang="${lang}"${lang === 'ar' ? ' dir="rtl"' : ''}>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${t.title}</title>
  <meta name="description" content="${t.description}">
  <meta name="theme-color" content="#0b0d18">
  <meta name="color-scheme" content="dark">
  <link rel="canonical" href="${url}">
  ${LANG_ORDER.map((l) => `<link rel="alternate" hreflang="${l}" href="${l === 'en' ? SITE : `${SITE}${l}/`}">`).join('\n  ')}
  <link rel="alternate" hreflang="x-default" href="${SITE}">
  <meta property="og:type" content="website">
  <meta property="og:site_name" content="Fogat">
  <meta property="og:title" content="${t.shareTitle}">
  <meta property="og:description" content="${t.shareText}">
  <meta property="og:url" content="${url}">
  <meta property="og:image" content="${SITE}assets/share-${shotLang}.jpg">
  <meta property="og:image:width" content="1200">
  <meta property="og:image:height" content="630">
  <meta property="og:locale" content="${LANG_META[lang][1]}">
  ${['en', 'es'].filter((l) => l !== lang).map((l) => `<meta property="og:locale:alternate" content="${LANG_META[l][1]}">`).join('\n  ')}
  <meta name="twitter:card" content="summary_large_image">
  <link rel="icon" href="${a}favicon.ico" sizes="any">
  <link rel="icon" type="image/svg+xml" href="${a}symbol.svg">
  <link rel="apple-touch-icon" href="${a}apple-touch-icon.png">
  <link rel="stylesheet" href="${a}site.css">
  <script src="${a}site.js" defer></script>
  <script src="${a}scenes.js" defer></script>
</head>
<body>
  <a class="skip-link" href="#${id.main}">${t.skip}</a>

  ${header(t, lang, where)}

  <main id="${id.main}" tabindex="-1">
    <section class="hero" aria-labelledby="hero-title">
      <div class="camp"><canvas data-camp="side" data-fire="1" aria-hidden="true"></canvas></div>
      <div class="wrap hero-text">
        <h1 id="hero-title">${t.hero.title}</h1>
        <p class="lead">${t.hero.lead}</p>
        <div class="actions">
          <a class="btn btn-primary btn-large" href="#${id.download}">${icon('download')}${t.hero.download}</a>
          <a class="btn btn-large" href="${a}fogat-demo.mp4" data-video>${icon('play')}${t.hero.video}</a>
        </div>
        <p class="hero-note">${t.hero.note}</p>
      </div>
      <div class="wrap showcase" id="${id.app}">
        <div class="tabs" role="tablist" aria-label="${t.app.label}">
          ${tabs.join('\n          ')}
        </div>
        <div class="shots">
          ${shots.join('\n          ')}
        </div>
      </div>
    </section>

    <section class="section" aria-labelledby="trailer-title">
      <div class="wrap">
        <div class="section-head">
          <h2 id="trailer-title">${t.trailer.title}</h2>
          <p>${t.trailer.text}</p>
        </div>
        <video class="trailer" controls playsinline preload="none" width="1280" height="720" poster="${a}trailer-still.jpg" src="${a}fogat-trailer.mp4" aria-label="${t.trailer.label}"></video>
      </div>
    </section>

    <section id="${id.engines}" class="section" aria-labelledby="engines-title">
      <div class="wrap">
        <div class="section-head">
          <h2 id="engines-title">${t.engines.title}</h2>
          <p>${t.engines.text}</p>
        </div>
        <ul class="engines">
          ${engines.join('\n          ')}
          <li class="engine-note">
            ${icon('users')}
            <h3>${t.engines.bedrock.title}</h3>
            <p>${t.engines.bedrock.text}</p>
          </li>
        </ul>
      </div>
    </section>

    <section id="${id.features}" class="section" aria-labelledby="features-title">
      <div class="wrap">
        <div class="section-head">
          <h2 id="features-title">${t.features.title}</h2>
          <p>${t.features.text}</p>
        </div>
        <ul class="things">
          ${things(t.features.items, t.features.next)}
        </ul>
      </div>
    </section>

    <section id="${id.phone}" class="section" aria-labelledby="phone-title">
      <div class="wrap phone">
        <div>
          <h2 id="phone-title">${t.phone.title}</h2>
          <p class="lead">${t.phone.text}</p>
          <ul class="ticks">
            ${t.phone.can.map((line) => `<li>${icon('check')}${line}</li>`).join('\n            ')}
          </ul>
          <details class="fold">
            <summary>${t.phone.steps}${icon('chevron-down', 'icon small')}</summary>
            <ol>
              ${t.phone.pair.map((line) => `<li>${line}</li>`).join('\n              ')}
            </ol>
            <p>${t.phone.note}</p>
          </details>
          <div class="actions">
            <a class="btn btn-primary" href="https://app.xero.lol">${icon('external')}${t.phone.open}</a>
            <a class="btn" href="${docsBase}#${docT.docs.phone}">${icon('file-text')}${t.phone.guide}</a>
          </div>
        </div>
        <div class="phones">
          <img src="${a}app/phone-home-${shotLang}.webp" alt="${t.phone.alt[0]}" width="390" height="800" loading="lazy">
          <img src="${a}app/phone-server-${shotLang}.webp" alt="${t.phone.alt[1]}" width="390" height="800" loading="lazy">
        </div>
      </div>
    </section>

    <section id="${id.security}" class="section" aria-labelledby="security-title">
      <div class="wrap">
        <div class="section-head">
          <h2 id="security-title">${t.security.title}</h2>
          <p>${t.security.text}</p>
        </div>
        <ul class="things">
          ${things(t.security.items)}
        </ul>
        <details class="fold">
          <summary>${t.security.fine}${icon('chevron-down', 'icon small')}</summary>
          <ul>
            ${t.security.points.map((line) => `<li>${line}</li>`).join('\n            ')}
          </ul>
          <p><a href="${docsBase}#${docT.docs.security}">${t.security.more}</a></p>
        </details>
      </div>
    </section>

    <section id="${id.how}" class="section" aria-labelledby="how-title">
      <div class="wrap">
        <div class="section-head">
          <h2 id="how-title">${t.how.title}</h2>
        </div>
        <ol class="steps">
          ${t.how.steps.map(([title, text], i) => `<li>
            <div class="bar" aria-hidden="true"><i style="width:${[35, 70, 100][i]}%"></i></div>
            <h3>${i + 1}. ${title}</h3>
            <p>${text}</p>
          </li>`).join('\n          ')}
        </ol>
      </div>
    </section>

    <section id="${id.download}" class="section" aria-labelledby="download-title">
      <div class="wrap get">
        <div>
          <h2 id="download-title">${t.get.title}</h2>
          <p class="lead">${t.get.text(VERSION)}</p>
          <h3>${t.get.warn}</h3>
          <p>${t.get.warnText}</p>
          <dl>
            ${t.get.first.map(([name, text]) => `<dt>${name}</dt><dd>${text}</dd>`).join('\n            ')}
          </dl>
        </div>
        <div>
          <ul class="downloads" aria-label="${t.get.all}">
            ${rows.join('\n            ')}
          </ul>
          <p class="download-links"><a href="${FILES}SHA256SUMS.txt">${t.get.sums}</a><a href="${REPO}/releases">${t.get.older}</a></p>
        </div>
      </div>
    </section>

    <section id="${id.faq}" class="section" aria-labelledby="faq-title">
      <div class="wrap faq">
        <h2 id="faq-title">${t.faq.title}</h2>
        <div>
          ${t.faq.items.map(([q, answer]) => `<details>
            <summary>${q}${icon('chevron-down', 'icon small')}</summary>
            <p>${answer}</p>
          </details>`).join('\n          ')}
        </div>
      </div>
    </section>

    <section class="end" aria-labelledby="end-title">
      <div class="camp"><canvas data-camp="middle" data-fire="0.75" aria-hidden="true"></canvas></div>
      <div class="wrap">
        <h2 id="end-title">${t.end.title}</h2>
        <p>${t.end.text}</p>
        <a class="btn btn-primary btn-large" href="#${id.download}">${icon('download')}${t.hero.download}</a>
      </div>
    </section>
  </main>

  ${footer(t, lang, where)}

  <dialog class="video" aria-label="${t.hero.videoLabel}">
    <button type="button" class="btn video-close" aria-label="${t.hero.close}">${icon('x')}</button>
    <video controls playsinline preload="none" width="1280" height="720" poster="${a}preview-still.jpg" src="${a}fogat-demo.mp4"></video>
  </dialog>
</body>
</html>
`;
}

/** One block of a documentation section, as written in docs-texts/. */
function blockHtml(block, t) {
  const [kind, body] = block;
  if (kind === 'p') return `<p>${body}</p>`;
  if (kind === 'h') return `<h3>${body}</h3>`;
  if (kind === 'steps') return `<ol>${body.map((line) => `<li>${line}</li>`).join('')}</ol>`;
  if (kind === 'list') return `<ul>${body.map((line) => `<li>${line}</li>`).join('')}</ul>`;
  if (kind === 'code') {
    const text = body.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
    return `<pre dir="ltr"><code>${text}</code></pre>`;
  }
  if (kind === 'table') {
    const head = body.heads.map((cell) => `<th scope="col">${cell}</th>`).join('');
    const rows = body.rows
      .map((row) => `<tr>${row.map((cell, i) => (i === 0 ? `<th scope="row">${cell}</th>` : `<td>${cell}</td>`)).join('')}</tr>`)
      .join('');
    return `<p class="scroll-hint">${t.scrollHint}</p><div class="table-scroll" role="region" aria-label="${body.label}" tabindex="0"><table class="data-table"><thead><tr>${head}</tr></thead><tbody>${rows}</tbody></table></div>`;
  }
  throw new Error(`Unknown documentation block: ${kind}`);
}

function docsPage(t, lang) {
  const lt = TEXTS[lang];
  const up = lang === 'en' ? '../' : '../../';
  const a = `${up}assets/`;
  const where = { up, home: '../', docs: true };
  const url = lang === 'en' ? `${SITE}docs/` : `${SITE}${lang}/docs/`;
  const shotLang = lang === 'es' ? 'es' : 'en';
  const toc = t.sections
    .map((s) => `<li><a href="#${s.id}">${s.title}</a></li>`)
    .join('\n              ');
  const sections = t.sections
    .map((s, i) => {
      const next = t.sections[i + 1];
      const nav = next
        ? `\n        <nav class="next-links" aria-label="${t.nextLabel}"><span>${t.nextLabel}</span> <a href="#${next.id}">${next.title}</a></nav>`
        : '';
      const blocks = s.blocks.map((b) => blockHtml(b, t)).join('\n        ');
      return `<section id="${s.id}" aria-labelledby="${s.id}-title">\n        <h2 id="${s.id}-title">${s.title}</h2>\n        ${blocks}${nav}\n      </section>`;
    })
    .join('\n\n      ');
  return `<!doctype html>
<!-- Written by scripts/site/build.mjs: change it there, not here. -->
<html lang="${lang}"${lang === 'ar' ? ' dir="rtl"' : ''}>
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>${t.meta.title}</title>
  <meta name="description" content="${t.meta.description}">
  <meta name="theme-color" content="#15171b">
  <meta name="color-scheme" content="dark">
  <link rel="canonical" href="${url}">
  ${DOC_LANGS.map((l) => `<link rel="alternate" hreflang="${l}" href="${l === 'en' ? `${SITE}docs/` : `${SITE}${l}/docs/`}">`).join('\n  ')}
  <link rel="alternate" hreflang="x-default" href="${SITE}docs/">
  <meta property="og:type" content="article">
  <meta property="og:site_name" content="Fogat">
  <meta property="og:title" content="${t.meta.shareTitle}">
  <meta property="og:description" content="${t.lead}">
  <meta property="og:url" content="${url}">
  <meta property="og:image" content="${SITE}assets/share-${shotLang}.jpg">
  <meta property="og:image:width" content="1200">
  <meta property="og:image:height" content="630">
  <meta property="og:locale" content="${LANG_META[lang][1]}">
  ${['en', 'es'].filter((l) => l !== lang).map((l) => `<meta property="og:locale:alternate" content="${LANG_META[l][1]}">`).join('\n  ')}
  <meta name="twitter:card" content="summary_large_image">
  <link rel="icon" href="${a}favicon.ico" sizes="any">
  <link rel="icon" type="image/svg+xml" href="${a}symbol.svg">
  <link rel="icon" type="image/png" sizes="192x192" href="${a}icon-192.png">
  <link rel="icon" type="image/png" sizes="512x512" href="${a}icon-512.png">
  <link rel="apple-touch-icon" href="${a}apple-touch-icon.png">
  <link rel="stylesheet" href="${a}site.css">
  <script src="${a}site.js" defer></script>
</head>
<body>
  <a class="skip-link" href="#${lt.ids.main}">${lt.skip}</a>

  ${header(lt, lang, where)}

  <main id="${lt.ids.main}" class="wrap-docs docs-layout" tabindex="-1">
    <aside class="docs-sidebar">
      <details class="toc-mobile">
        <summary>${t.tocTitle}</summary>
        <nav class="toc" aria-label="${t.tocTitle}">
          <ul>
              ${toc}
          </ul>
        </nav>
      </details>
      <nav class="toc toc-desktop" aria-label="${t.sectionsLabel}">
        <p class="toc-title">${t.tocTitle}</p>
        <ul>
              ${toc}
        </ul>
      </nav>
    </aside>

    <article class="docs-content">
      <header class="docs-intro">
        <p class="eyebrow">${t.eyebrow}</p>
        <h1>${t.heading}</h1>
        <p class="lead">${t.lead}</p>
        <p class="docs-meta">${t.intro.before} <a href="#${t.sections[0].id}">${t.intro.start}</a>, ${t.intro.middle} <a href="https://github.com/raimondarias/Fogat/releases/latest">${t.intro.download}</a>.</p>
      </header>

      ${sections}
    </article>
  </main>

  ${footer(lt, lang, where)}
</body>
</html>
`;
}

const scenes = await build({
  entryPoints: [join(root, 'scripts/site/scenes.ts')],
  bundle: true,
  minify: true,
  format: 'iife',
  target: 'es2020',
  write: false,
});
assertComplete();
write(join(site, 'assets/scenes.js'), scenes.outputFiles[0].text);
for (const lang of LANG_ORDER) {
  write(join(site, lang === 'en' ? 'index.html' : `${lang}/index.html`), page(TEXTS[lang], lang));
}
for (const lang of DOC_LANGS) {
  write(join(site, lang === 'en' ? 'docs/index.html' : `${lang}/docs/index.html`), docsPage(DOCS[lang], lang).replaceAll('{version}', VERSION));
}
if (check && stale) process.exit(1);
