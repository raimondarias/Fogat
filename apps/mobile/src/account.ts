/**
 * Who this is, by their Discord account, and the servers other people share
 * with them. auth.xero.lol only introduces them: each PC decides by itself.
 */
import { reactive } from 'vue';

import { app, native } from './here';
import { t } from './i18n';
import { choose, enter, forget, link, type GuestProblem, type Permission } from './link';
import * as store from './store';

const AUTH: string = import.meta.env.VITE_AUTH ?? 'https://auth.xero.lol';

export interface Invitation {
  id: string;
  /** The name of whoever shares it. */
  host: string;
  room: string;
  pc: string;
  server: number;
  name: string;
  kind: string;
  may: Permission[];
  /** Seconds since 1970. */
  until: number | null;
  accepted: boolean;
}

export const account = reactive({
  person: '',
  name: '',
  /** Null until the first answer. */
  invitations: null as Invitation[] | null,
  /** The shared server to open as soon as its PC lists it. */
  opening: null as number | null,
});
export const pending = (): number => account.invitations?.filter((one) => !one.accepted).length ?? 0;

const text64 = (bytes: Uint8Array): string => btoa(String.fromCharCode(...bytes)).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '');
const bytes64 = (text: string): Uint8Array => Uint8Array.from(atob(text.replaceAll('-', '+').replaceAll('_', '/')), (c) => c.charCodeAt(0));

class SignedOut extends Error {}

async function call<T>(what: string, body: object, token = ''): Promise<T> {
  if (app) return read<T>(...(await native<[number, unknown]>('here_web', { what, body, token })));
  let answer: Response;
  try {
    answer = await fetch(`${AUTH}/v1/web/${what}`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', ...(token ? { authorization: `Bearer ${token}` } : {}) },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(15_000),
    });
  } catch {
    throw new Error(t('pair.problem.network'));
  }
  return read<T>(answer.status, answer.ok ? await answer.json() : null);
}
function read<T>(status: number, value: unknown): T {
  if (status >= 200 && status < 300) return value as T;
  if (status === 401) throw new SignedOut(t('shared.again'));
  throw new Error(t(status === 429 ? 'shared.slow' : 'shared.failed'));
}

/** With the session of this browser. One that no longer counts is forgotten. */
async function mine<T>(what: string, body: object): Promise<T> {
  const session = await store.session();
  try {
    if (!session) throw new SignedOut(t('shared.again'));
    return await call<T>(what, body, session.token);
  } catch (error) {
    if (error instanceof SignedOut) {
      await store.endSession();
      Object.assign(account, { person: '', name: '', invitations: null });
    }
    throw error;
  }
}

interface List {
  person: string;
  name: string;
  invitations: Invitation[];
}
async function take({ person, name, invitations }: List) {
  Object.assign(account, { person, name, invitations });
  // What is no longer shared leaves this device too.
  const rooms = new Set(invitations.filter((one) => one.accepted).map((one) => one.room));
  for (const one of (await store.links()).all) if (one.guest && (one.guest !== person || !rooms.has(one.room))) await forget(one.room);
}

export async function startAccount() {
  const session = await store.session().catch(() => undefined);
  if (session) Object.assign(account, { person: session.person, name: session.name });
}
export const refresh = async (): Promise<void> => take(await mine<List>('invitations', {}));

/** In the app, the account of this phone already says who it is: nothing more to sign in to. */
export async function enterWithAccount() {
  const { session, person, name } = await native<{ session: string; person: string; name: string }>('here_session');
  await store.saveSession({ token: session, person, name });
  Object.assign(account, { person, name });
  await refresh();
}

/** Goes to Discord. The secret stays here: only this browser can finish it. */
export async function signIn() {
  const verifier = text64(crypto.getRandomValues(new Uint8Array(32)));
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(verifier));
  await store.write('verifier', verifier);
  const { url } = await call<{ url: string }>('discord', { challenge: text64(new Uint8Array(digest)) });
  location.assign(url);
}

/** Back from Discord. */
export async function finishSignIn(ticket: string) {
  const verifier = await store.read<string>('verifier');
  await store.erase('verifier');
  if (!verifier) throw new Error(t('shared.failed'));
  const { session, person, name } = await call<{ session: string; person: string; name: string }>('enter', { ticket, verifier });
  await store.saveSession({ token: session, person, name });
  Object.assign(account, { person, name });
  await refresh();
}

export async function signOut() {
  await mine('leave', {}).catch(() => undefined);
  await store.endSession();
  for (const one of (await store.links()).all) if (one.guest) await forget(one.room);
  Object.assign(account, { person: '', name: '', invitations: null, opening: null });
}

export async function answer(invitation: Invitation, accept: boolean) {
  await take(await mine<List>('answer', { id: invitation.id, accept }));
}

/** Opens a shared server. The first time from here, its owner has to accept: then `number` arrives. */
export async function open(invitation: Invitation, device: string, number: (text: string) => void, stop: AbortSignal) {
  if (link.pcs.some((one) => one.room === invitation.room)) await choose(invitation.room);
  else {
    const badge = async (key: Uint8Array) => (await mine<{ badge: string }>('badge', { id: invitation.id, key: text64(key) })).badge;
    const host = { room: invitation.room, pc: bytes64(invitation.pc), name: invitation.host, person: account.person };
    await enter(host, device, badge, number, stop);
  }
  account.opening = invitation.server;
}

const PROBLEMS = { refused: 'shared.hostRefused', pcOff: 'shared.hostOff', gone: 'shared.gone', network: 'pair.problem.network' } as const;
/** Why it could not be entered, to show it. */
export function whyNot(error: unknown, name: string): string {
  const what = (error as Error).message;
  return what in PROBLEMS ? t(PROBLEMS[what as keyof typeof PROBLEMS & GuestProblem], { name }) : what;
}
