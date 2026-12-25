import { computed, ref } from 'vue';

import * as api from '../api';
import type { KnownPlayer, PlayerList } from '../api';
import { formatDate, t } from '../i18n';
import { confirm } from './feedback';
import { run, useServer } from './servers';

export const formatMoment = (seconds: number) => formatDate(new Date(seconds * 1000).toISOString(), true);

export const banLabel = (player: KnownPlayer) =>
  player.bannedUntil ? t('players.bannedUntil', { date: formatMoment(player.bannedUntil) }) : t('players.isBanned');

/** An address among the names, as the history writes the ones of banned IPs. */
export const isAddress = (value: string) => /^(\d{1,3}\.){3}\d{1,3}$|:/.test(value);

/** What can be done to the players of a server. `changed` runs after each thing. */
export function usePlayerActions(serverId: () => number, changed: () => void) {
  const { state } = useServer(serverId);
  const working = ref(false);
  /** While it starts, a server neither reads its files nor takes commands. */
  const blocked = computed(() => Boolean(state.value?.running && !state.value.ready));

  async function change(action: () => Promise<unknown>, success?: string): Promise<boolean> {
    working.value = true;
    const done = await run(action, success);
    working.value = false;
    changed();
    return done;
  }

  const setList = (name: string, list: PlayerList, on: boolean, reason?: string, until?: number) =>
    change(() =>
      on
        ? api.addPlayer(serverId(), list, name, reason, until)
        : api.removePlayer(serverId(), list, name),
    );

  const act = (action: api.PlayerAction, name: string, value = '', success = t('players.done')) =>
    change(() => api.playerAction(serverId(), action, name, value), success);

  async function message(name: string) {
    const { confirmed, text } = await confirm({
      title: t('players.messageTitle', { name }),
      text: '',
      confirmLabel: t('console.send'),
      input: { label: t('players.messageLabel'), value: '' },
    });
    if (confirmed && text.trim()) await act('message', name, text.trim(), t('players.messageSent'));
  }

  async function kick(name: string) {
    const { confirmed, text } = await confirm({
      title: t('players.kickTitle', { name }),
      text: t('players.kickText'),
      confirmLabel: t('players.kick'),
      danger: true,
      input: { label: t('players.reason'), value: '', optional: true },
    });
    if (confirmed) await act('kick', name, text.trim(), t('players.kicked', { name }));
  }

  async function mode(name: string, value: string) {
    if (!value) return;
    const label = t(`value.${value as api.GameMode}`);
    await act('gameMode', name, value, t('players.modeSet', { name, mode: label }));
  }

  return { working, blocked, change, setList, act, message, kick, mode };
}
