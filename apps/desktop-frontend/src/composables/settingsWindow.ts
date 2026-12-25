import { ref } from 'vue';

export const SETTINGS_GROUPS = [
  { title: 'settings.group.look', sections: ['appearance'] },
  { title: 'settings.group.servers', sections: ['backups', 'servers', 'java', 'addresses'] },
  { title: 'settings.group.account', sections: ['phones', 'account'] },
  { title: 'settings.group.help', sections: ['updates', 'help'] },
] as const;
export type SettingsSection = (typeof SETTINGS_GROUPS)[number]['sections'][number];

/** Chosen with "Always do this" on closing, for settings that are already open. */
export const rememberedClose = ref<'background' | 'stop' | null>(null);

/** Section of Fogat's settings on screen, over whatever page was open. */
export const settingsSection = ref<SettingsSection | null>(null);

export function openSettings(section: SettingsSection = 'appearance'): void {
  settingsSection.value = section;
}
