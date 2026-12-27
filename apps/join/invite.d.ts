export const SCENES: string[];
export interface Shown {
  name: string;
  kind: string;
  version: string;
  mods: string[];
  others: string[];
  design: object | null;
  [key: string]: unknown;
}
export function tidy(raw: unknown): Shown | null;
