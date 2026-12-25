import { ref } from 'vue';

export const SETTINGS_SECTIONS = ['appearance', 'backups', 'servers', 'java', 'help'] as const;
export type SettingsSection = (typeof SETTINGS_SECTIONS)[number];

/** Section of Fogat's settings on screen, over whatever page was open. */
export const settingsSection = ref<SettingsSection | null>(null);

export function openSettings(section: SettingsSection = 'appearance'): void {
  settingsSection.value = section;
}
