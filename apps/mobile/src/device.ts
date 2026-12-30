import { t } from './i18n';

/** What this phone, tablet or computer is called on the other side, until its owner says otherwise. */
export function thisDevice(): string {
  const agent = navigator.userAgent;
  if (/iPhone/.test(agent)) return 'iPhone';
  if (/iPad/.test(agent) || (/Mac/.test(agent) && navigator.maxTouchPoints > 1)) return 'iPad';
  if (/Android/.test(agent)) return /Android[^;]*; ([^;)]{2,30}?)(?: Build|\)|;)/.exec(agent)?.[1]?.replace(/^K$/, 'Android') ?? 'Android';
  const browser = /Edg\//.test(agent) ? 'Edge' : /Firefox\//.test(agent) ? 'Firefox' : /Chrome\//.test(agent) ? 'Chrome' : /Safari\//.test(agent) ? 'Safari' : '';
  const system = /Windows/.test(agent) ? 'Windows' : /Mac/.test(agent) ? 'macOS' : /Linux|CrOS/.test(agent) ? 'Linux' : '';
  return [browser, system].filter(Boolean).join(' · ') || t('pair.phone');
}
