import { s } from '../../i18n';
import { link, type Server } from '../../link';
import { PAGES, type Page } from '../../route';

const usesPlugins = (kind: string) => ['Paper', 'Purpur', 'Leaf', 'Arclight', 'Spigot', 'Folia', 'Sponge', 'Soulshale'].includes(kind);

const KEYS: Record<Exclude<Page, 'content'>, string> = { properties: 'tabs.properties', gamerules: 'tabs.gamerules', startup: 'tabs.startup', tasks: 'tabs.schedules', worlds: 'tabs.worlds', files: 'tabs.files' };
export const pageTitle = (page: Page, server: Server): string =>
  s(page === 'content' ? (usesPlugins(server.kind) ? 'tabs.plugins' : 'tabs.mods') : KEYS[page]);

/** What that server has, as far as that Fogat lets a phone go. */
export const pagesOf = (server: Server): Page[] =>
  PAGES.filter((page) => {
    if (page === 'files') return link.features >= 3;
    if (page !== 'content' && page !== 'worlds') return true;
    return link.features >= 2 && (page === 'worlds' || !['Vanilla', 'Bedrock'].includes(server.kind));
  });
