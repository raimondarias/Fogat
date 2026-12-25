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
  pcName: string;
  /** This phone's private key, encrypted with a key the browser never hands out. */
  sealed: ArrayBuffer;
  iv: Uint8Array;
}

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

export async function saveLink(link: Pick<Link, 'room' | 'pc' | 'pcName'>, key: Uint8Array): Promise<Link> {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const sealed = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, await lockKey(), key as BufferSource);
  const whole: Link = { room: link.room, pc: link.pc, pcName: link.pcName, sealed, iv };
  // Without this the browser may forget it when space runs out.
  void navigator.storage?.persist?.().catch(() => false);
  return whole;
}

export async function openKey(link: Link): Promise<Uint8Array> {
  const plain = await crypto.subtle.decrypt({ name: 'AES-GCM', iv: link.iv as BufferSource }, await lockKey(), link.sealed);
  return new Uint8Array(plain);
}

export async function forget(room: string): Promise<Link[]> {
  const all = (await links()).all.filter((one) => one.room !== room);
  await write('links', all);
  if (!all.length) await erase('lock');
  return all;
}
