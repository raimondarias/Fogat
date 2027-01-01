import { app, bridge, native } from './here';

/** The part of a WebSocket that the conversation with a PC needs. */
export interface Socket {
  binaryType: BinaryType;
  readonly readyState: number;
  onopen: ((event: Event) => void) | null;
  onmessage: ((event: MessageEvent) => void) | null;
  onclose: ((event: CloseEvent) => void) | null;
  onerror: ((event: Event) => void) | null;
  send(data: string | BufferSource): void;
  close(): void;
}

type Piece = { text: string } | { data: string };
const text64 = (bytes: Uint8Array): string => {
  let text = '';
  // In parts: too many arguments at once do not fit.
  for (let at = 0; at < bytes.length; at += 8192) text += String.fromCharCode(...bytes.subarray(at, at + 8192));
  return btoa(text);
};
const bytes64 = (text: string): ArrayBuffer => Uint8Array.from(atob(text), (c) => c.charCodeAt(0)).buffer;

let next = 1;

/** The same through the app. What it carries is already encrypted here. */
class AppSocket implements Socket {
  binaryType: BinaryType = 'arraybuffer';
  readyState: number = WebSocket.CONNECTING;
  onopen: Socket['onopen'] = null;
  onmessage: Socket['onmessage'] = null;
  onclose: Socket['onclose'] = null;
  onerror: Socket['onerror'] = null;
  private id = next++;
  private queue: Piece[] = [];
  private sending = false;

  constructor() {
    const heard = new bridge!.core.Channel<Piece | null>();
    heard.onmessage = (piece) => {
      if (this.readyState === WebSocket.CLOSED) return;
      // Nothing is said twice: when it answers, and when it ends.
      if (!piece && this.readyState === WebSocket.OPEN) this.end();
      else if (!piece) {
        this.readyState = WebSocket.OPEN;
        this.onopen?.(new Event('open'));
      } else this.onmessage?.(new MessageEvent('message', { data: 'text' in piece ? piece.text : bytes64(piece.data) }));
    };
    native('here_line', { id: this.id, heard }).catch(() => this.end());
  }

  private end() {
    if (this.readyState === WebSocket.CLOSED) return;
    this.readyState = WebSocket.CLOSED;
    this.onclose?.(new CloseEvent('close'));
  }

  send(data: string | BufferSource) {
    if (typeof data === 'string') this.queue.push({ text: data });
    else this.queue.push({ data: text64(ArrayBuffer.isView(data) ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength) : new Uint8Array(data)) });
    void this.flush();
  }

  /** One after another: in another order the PC could not read them. */
  private async flush() {
    if (this.sending) return;
    this.sending = true;
    try {
      while (this.queue.length) await native('here_say', { id: this.id, pieces: this.queue.splice(0) });
    } catch {
      this.end();
    }
    this.sending = false;
  }

  close() {
    this.readyState = WebSocket.CLOSED;
    void native('here_hang_up', { id: this.id }).catch(() => undefined);
  }
}

function url(): string {
  const local = location.hostname === 'localhost' || location.hostname === '127.0.0.1';
  const scheme = location.protocol === 'https:' || !local ? 'wss' : 'ws';
  return `${scheme}://${location.host}/relay/phone`;
}

/** A way to the relay. */
export const dial = (): Socket => (app ? new AppSocket() : (new WebSocket(url()) as Socket));
