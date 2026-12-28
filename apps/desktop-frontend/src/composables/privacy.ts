import { ref } from 'vue';

/** Streamer mode: addresses, paths and accounts are hidden on screen. */
export const streamerMode = ref(false);
export const HIDDEN = '••••••••';

export function applyStreamer(on: boolean): void {
  streamerMode.value = on;
  document.documentElement.toggleAttribute('data-private', on);
  localStorage.setItem('fogat-streamer', String(on));
}

export function rememberedStreamer(): boolean {
  return localStorage.getItem('fogat-streamer') === 'true';
}

/** Hides what looks like a path, an address, an IP or an account in free text. */
export function maskSensitive(text: string): string {
  if (!streamerMode.value || !text) return text;
  return text
    .replace(/\bhttps?:\/\/[^\s<>"']+/gi, 'https://••••••')
    .replace(/\b[a-z0-9._%+-]+@[a-z0-9.-]+\.[a-z]{2,}\b/gi, '•••@•••')
    .replace(/\b[a-z0-9-]+(?:\.[a-z0-9-]+)*\.(?:xero\.lol|playit\.gg|forgecdn\.net|modrinth\.com|curseforge\.com)\b/gi, '••••••')
    .replace(/\b(?:localhost|127\.0\.0\.1):\d+\b/gi, 'localhost:••••')
    .replace(/(?:\/Users|\/home|\/var|\/opt|\/Applications|\/Volumes|\/private|\/tmp|\/etc|\/root|\/mnt|\/media)\/[^\s"'<>),;]+/g, '••••••')
    .replace(/\b[A-Za-z]:\\(?:[^\s"'<>),;]+)/g, '••••••')
    .replace(/\b(?:\d{1,3}\.){3}\d{1,3}\b/g, '•••.•••.•••.•••');
}

/** A whole value that should not be read on stream, such as a username or phone name. */
export function privateValue(text: string): string {
  return streamerMode.value && text ? HIDDEN : text;
}
