import type { Shown } from './invite.js';

export type Translate = (key: string, values?: Record<string, string | number>) => string;
export function translator(words: Record<string, string>): Translate;
export function showInvitation(
  root: HTMLElement,
  options: {
    t: Translate;
    invitation: Shown;
    said: string;
    picture: (raw: string) => string;
    find?: (ids: string[]) => Promise<{ mods: object[]; gone: number }>;
  },
): string;
