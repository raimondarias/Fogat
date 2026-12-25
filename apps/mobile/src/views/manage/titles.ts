import { s } from '../../i18n';
import type { Page } from '../../route';

const KEYS: Record<Page, string> = { properties: 'tabs.properties', gamerules: 'tabs.gamerules', startup: 'tabs.startup', tasks: 'tabs.schedules' };
export const pageTitle = (page: Page): string => s(KEYS[page]);
