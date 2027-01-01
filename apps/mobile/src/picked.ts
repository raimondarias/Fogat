/** What the person picks among the files of the phone: only the page can read it. */
import { native } from './here';

/** Of each piece. A multiple of 3, so that only the last one is padded. */
const PIECE = 768 * 1024;

function read(piece: Blob): Promise<string> {
  return new Promise((done, failed) => {
    const reader = new FileReader();
    reader.onload = () => done(String(reader.result).split(',')[1] ?? '');
    reader.onerror = () => failed(reader.error);
    reader.readAsDataURL(piece);
  });
}

/** Gives the files to the engine and tells `use` where they are. They are not kept afterwards. */
export async function withPicked(files: File[], tell: (part: number) => void, use: (paths: string[]) => Promise<unknown>) {
  const total = files.reduce((sum, file) => sum + file.size, 0) || 1;
  let sent = 0;
  const paths: string[] = [];
  try {
    for (const [number, file] of files.entries()) {
      let at = 0;
      let path = '';
      do {
        const piece = file.slice(at, at + PIECE);
        path = await native<string>('here_take_in', { number, name: file.name, at, data: await read(piece) });
        at += piece.size;
        sent += piece.size;
        tell(sent / total);
      } while (at < file.size);
      paths.push(path);
    }
    await use(paths);
  } finally {
    await native('here_drop_taken').catch(() => undefined);
  }
}
