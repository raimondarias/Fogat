import type { TextKey } from './i18n';

/** The same as `Design` in fogat-protocol, which checks it when it is saved. */
export interface PageDesign {
  background: string;
  card: string;
  accent: string;
  font: 'system' | 'rounded' | 'serif' | 'mono';
  corners: 'square' | 'soft' | 'round';
  centered: boolean;
  /** A landscape, the name of a picture or nothing. */
  backdrop: string;
  banner: string;
  logo: string;
  title: string;
  intro: string;
  blocks: PageBlock[];
}

export interface PageLink {
  label: string;
  url: string;
}
export interface PageQuestion {
  question: string;
  answer: string;
}
export type PageBlock =
  | { kind: 'join' }
  | { kind: 'players' }
  | { kind: 'map'; title: string }
  | { kind: 'text'; title: string; text: string }
  | { kind: 'rules'; title: string; items: string[] }
  | { kind: 'gallery'; title: string; images: string[] }
  | { kind: 'links'; title: string; links: PageLink[] }
  | { kind: 'faq'; title: string; items: PageQuestion[] };
export type BlockKind = PageBlock['kind'];

/** As in fogat-protocol. */
export const MOST_BLOCKS = 20;
export const MOST_ITEMS = 20;

export const NEW_BLOCKS: Record<BlockKind, () => PageBlock> = {
  join: () => ({ kind: 'join' }),
  text: () => ({ kind: 'text', title: '', text: '' }),
  rules: () => ({ kind: 'rules', title: '', items: [] }),
  gallery: () => ({ kind: 'gallery', title: '', images: [] }),
  links: () => ({ kind: 'links', title: '', links: [{ label: '', url: '' }] }),
  faq: () => ({ kind: 'faq', title: '', items: [{ question: '', answer: '' }] }),
  players: () => ({ kind: 'players' }),
  map: () => ({ kind: 'map', title: '' }),
};
/** The page has these once at most. */
export const SINGLE: readonly BlockKind[] = ['join', 'players', 'map'];

type Look = Pick<PageDesign, 'background' | 'card' | 'accent' | 'font' | 'corners' | 'centered' | 'backdrop' | 'banner'>;

const template = (background: string, card: string, accent: string, more: Partial<Look> = {}): Look => ({
  background,
  card,
  accent,
  font: 'system',
  corners: 'soft',
  centered: true,
  backdrop: '',
  banner: '',
  ...more,
});

export const TEMPLATES: { label: TextKey; look: Look }[] = [
  { label: 'design.template.fogat', look: template('#15171b', '#1d2026', '#ff6b1a', { centered: false }) },
  { label: 'design.template.night', look: template('#10142b', '#1a2040', '#ffd27a', { banner: 'welcome', corners: 'round' }) },
  { label: 'design.template.meadow', look: template('#eaf6ff', '#ffffff', '#2f8f4e', { banner: 'vanilla', font: 'rounded', corners: 'round' }) },
  { label: 'design.template.souls', look: template('#0d1b1e', '#13262b', '#3fd0c9', { banner: 'soulshale' }) },
  { label: 'design.template.amethyst', look: template('#1d1030', '#2a1846', '#c993ec', { backdrop: 'purpur' }) },
  { label: 'design.template.forge', look: template('#1a1210', '#2a1c17', '#ff7a1f', { banner: 'forge', corners: 'square', font: 'mono' }) },
  { label: 'design.template.paper', look: template('#f6efe0', '#fffaf0', '#8a4b1f', { font: 'serif', corners: 'square', centered: false }) },
];

export const usualDesign = (): PageDesign => ({ ...TEMPLATES[0]!.look, logo: '', title: '', intro: '', blocks: [{ kind: 'join' }] });

export const isSecure = (raw: string) => {
  try {
    const url = new URL(raw);
    return url.protocol === 'https:' && url.hostname.includes('.') && !url.username && !url.password;
  } catch {
    return false;
  }
};

/** What is saved: without what was left empty, and addresses as browsers write them. */
export function finished(design: PageDesign): PageDesign {
  return {
    ...design,
    blocks: design.blocks.map((block) => {
      if (block.kind === 'rules') return { ...block, items: block.items.filter((one) => one.trim()) };
      if (block.kind === 'links') {
        return { ...block, links: block.links.filter((one) => isSecure(one.url)).map((one) => ({ ...one, url: new URL(one.url).href })) };
      }
      return block;
    }),
  };
}

/** A little under what fogat-protocol accepts. */
const LARGEST = 1_400_000;

/**
 * A picture ready for the page, in base64: small, and without what the camera
 * wrote inside it, such as the place.
 */
export async function preparePicture(file: File, longest: number): Promise<string> {
  const picture = await createImageBitmap(file);
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('2d', { willReadFrequently: true });
  if (!context || !picture.width || !picture.height) throw new Error('no picture');
  let scale = Math.min(1, longest / Math.max(picture.width, picture.height));
  for (let turn = 0; turn < 8; turn++) {
    canvas.width = Math.max(1, Math.round(picture.width * scale));
    canvas.height = Math.max(1, Math.round(picture.height * scale));
    context.drawImage(picture, 0, 0, canvas.width, canvas.height);
    const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
    let clear = false;
    for (let i = 3; i < data.length && !clear; i += 4) clear = data[i]! < 255;
    // Small ones may be pixel art, which a JPEG spoils.
    const kinds = clear || Math.max(canvas.width, canvas.height) <= 256 ? ['image/png'] : ['image/jpeg'];
    for (const kind of kinds) {
      const url = canvas.toDataURL(kind, 0.86);
      const encoded = url.slice(url.indexOf(',') + 1);
      if (url.startsWith(`data:${kind}`) && (encoded.length * 3) / 4 <= LARGEST) return encoded;
    }
    scale *= 0.75;
  }
  throw new Error('too large');
}
