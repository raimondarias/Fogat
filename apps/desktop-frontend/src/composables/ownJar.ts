import { open } from '@tauri-apps/plugin-dialog';

import * as api from '../api';
import { t } from '../i18n';

export interface PickedJar extends api.JarInfo {
  path: string;
  name: string;
}

/** Asks for a server.jar and looks at what it is; nothing if none was chosen. */
export async function pickOwnJar(): Promise<PickedJar | null> {
  const path = await open({
    multiple: false,
    title: t('create.customPick'),
    filters: [{ name: 'server.jar', extensions: ['jar'] }],
  });
  if (typeof path !== 'string') return null;
  return { ...(await api.inspectServerJar(path)), path, name: path.split(/[\\/]/).at(-1) ?? path };
}
