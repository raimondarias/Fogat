import { inside } from '../../here';
import { isBedrock } from '../../kinds';
import { s } from '../../i18n';
import { link, may, type Permission, type Server } from '../../link';
import { PAGES, type Page } from '../../route';

const usesPlugins = (kind: string) => ['Paper', 'Purpur', 'Leaf', 'Arclight', 'Spigot', 'Folia', 'Sponge', 'Soulshale'].includes(kind);

const KEYS: Record<Exclude<Page, 'content'>, string> = { properties: 'tabs.properties', gamerules: 'tabs.gamerules', startup: 'tabs.startup', tasks: 'tabs.schedules', worlds: 'tabs.worlds', files: 'tabs.files', address: 'friends.internetTitle', access: 'tabs.access', version: 'version.section' };
export const pageTitle = (page: Page, server: Server): string =>
  s(page === 'content' ? (usesPlugins(server.kind) ? 'tabs.plugins' : 'tabs.mods') : KEYS[page]);

const NEEDS: Partial<Record<Page, Permission>> = { properties: 'settings', gamerules: 'settings', tasks: 'settings', content: 'content', worlds: 'worlds', files: 'files' };

/** What that server has, as far as that Fogat lets a phone go. */
export const pagesOf = (server: Server): Page[] =>
  PAGES.filter((page) => {
    // Nobody asks a PC for this: it is done there.
    if (page === 'address' || page === 'access') return inside.value;
    if (page === 'version') return inside.value;
    // It has none.
    if (page === 'gamerules' && server.kind === 'Altay') return false;
    const need = NEEDS[page];
    // The memory and the rest of the startup are only its owner's.
    if (link.guest && !(need && may(server.id, need))) return false;
    if (page === 'files') return link.features >= 3;
    if (page !== 'content' && page !== 'worlds') return true;
    // Its plugins need a part of Linux that a phone does not have.
    if (page === 'content' && inside.value && server.kind === 'Soulshale') return false;
    return link.features >= 2 && (page === 'worlds' || !(['Vanilla', 'Horizon'].includes(server.kind) || isBedrock(server.kind)));
  });
