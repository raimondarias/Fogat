import type { Permission } from '../../link';

/** Somebody with access to a server, as `guests.rs` tells it. */
export interface Guest {
  /** Their Discord id. */
  person: string;
  /** Known once they answer. */
  name: string | null;
  may: Permission[];
  /** Seconds since 1970, like the rest. */
  until: number | null;
  /** Nothing while our servers do not say it. */
  state: 'pending' | 'accepted' | 'declined' | null;
  connected: boolean;
  devices: { id: number; label: string; lastSeen: number | null }[];
}
export interface Guests {
  people: Guest[];
  log: { at: number; name: string; action: string; detail: string; ok: boolean }[];
  error: string | null;
}
