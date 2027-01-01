/** What this phone remembers, in its own IndexedDB. */
const NAME = 'fogat';

function open(): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open(NAME, 1);
    request.onupgradeneeded = () => request.result.createObjectStore('kv');
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  });
}

async function use<T>(mode: IDBTransactionMode, work: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  const db = await open();
  try {
    return await new Promise<T>((resolve, reject) => {
      const tx = db.transaction('kv', mode);
      const request = work(tx.objectStore('kv'));
      tx.oncomplete = () => resolve(request.result);
      tx.onerror = tx.onabort = () => reject(tx.error);
    });
  } finally {
    db.close();
  }
}

export const read = <T>(key: string): Promise<T | undefined> => use('readonly', (s) => s.get(key) as IDBRequest<T | undefined>);
export const write = (key: string, value: unknown): Promise<unknown> => use('readwrite', (s) => s.put(value, key));
export const erase = (key: string): Promise<unknown> => use('readwrite', (s) => s.delete(key));

/** One of the PCs this phone controls. Each has its own key. */
export interface Link {
  room: string;
  pc: Uint8Array;
  /** For a guest, the name of whoever shares it: that of the PC is not theirs to know. */
  pcName: string;
  /** The name given to it on this phone, which goes before its own. */
  alias?: string;
  /** The Discord id of the person signed in here when it is somebody else's PC. */
  guest?: string;
  /** The key of that PC when it can handle the servers of this phone. Empty if the
   * person said no, and missing if they have not been asked. */
  back?: string;
  /** The public half of the key, for a guest: it goes in their badge. */
  key?: string;
  /** This phone's private key, encrypted with a key the browser never hands out. */
  sealed: ArrayBuffer;
  iv: Uint8Array;
}

export const nameOf = (link: Link): string => link.alias || link.pcName;

async function lockKey(): Promise<CryptoKey> {
  const kept = await read<CryptoKey>('lock');
  if (kept) return kept;
  const made = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
  await write('lock', made);
  return made;
}

/** Every paired PC, and the one on screen. */
export async function links(): Promise<{ all: Link[]; current: string | undefined }> {
  return { all: (await read<Link[]>('links')) ?? [], current: await read<string>('current') };
}

/** Adds a PC, or replaces what was known about it. */
export async function keepLink(link: Link): Promise<Link[]> {
  const { all } = await links();
  const at = all.findIndex((one) => one.room === link.room);
  if (at < 0) all.push(link);
  else all[at] = link;
  await write('links', all);
  return all;
}

type Sealed = Pick<Link, 'sealed' | 'iv'>;
async function seal(plain: Uint8Array): Promise<Sealed> {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  return { sealed: await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, await lockKey(), plain as BufferSource), iv };
}
async function unseal({ sealed, iv }: Sealed): Promise<Uint8Array> {
  return new Uint8Array(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: iv as BufferSource }, await lockKey(), sealed));
}

export async function saveLink(link: Pick<Link, 'room' | 'pc' | 'pcName' | 'alias' | 'guest' | 'key'>, key: Uint8Array): Promise<Link> {
  const whole: Link = { room: link.room, pc: link.pc, pcName: link.pcName, ...(link.alias ? { alias: link.alias } : {}), ...(link.guest ? { guest: link.guest } : {}), ...(link.key ? { key: link.key } : {}), ...(await seal(key)) };
  // Without this the browser may forget it when space runs out.
  void navigator.storage?.persist?.().catch(() => false);
  return whole;
}

export const openKey = (link: Link): Promise<Uint8Array> => unseal(link);

async function dropLock() {
  if (!(await links()).all.length && !(await read('session'))) await erase('lock');
}

export async function forget(room: string): Promise<Link[]> {
  const all = (await links()).all.filter((one) => one.room !== room);
  await write('links', all);
  await dropLock();
  return all;
}

/** Whoever signed in with Discord here. */
export interface Session {
  token: string;
  person: string;
  name: string;
}
export async function saveSession({ token, person, name }: Session): Promise<void> {
  await write('session', { person, name, ...(await seal(new TextEncoder().encode(token))) });
}
export async function session(): Promise<Session | undefined> {
  const kept = await read<Omit<Session, 'token'> & Sealed>('session');
  return kept && { person: kept.person, name: kept.name, token: new TextDecoder().decode(await unseal(kept)) };
}
export async function endSession(): Promise<void> {
  await erase('session');
  await dropLock();
}
