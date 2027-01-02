/** What a new server can be, before choosing its software. */
export type Edition = 'java' | 'bedrock' | 'crossplay' | 'modpack' | 'custom';

/** The software of each one, in the order of its cards. */
export const KINDS_OF: Record<'java' | 'bedrock' | 'crossplay', string[]> = {
  java: [
    'Paper', 'Leaf', 'Purpur', 'Spigot', 'Folia', 'Arclight', 'Sponge', 'Soulshale',
    'Fabric', 'NeoForge', 'Forge', 'Quilt', 'Vanilla', 'Horizon',
  ],
  bedrock: ['Bedrock', 'Endstone', 'Altay', 'Chorus'],
  // The ones that Geyser works with, and the one that does not need it.
  crossplay: ['Paper', 'Leaf', 'Purpur', 'Spigot', 'Soulshale', 'Fabric', 'NeoForge'],
};

/** What a .jar of one's own can be based on, like in the core. */
export const OWN_JAR_KINDS = ['Vanilla', 'Paper', 'Purpur', 'Leaf', 'Spigot', 'Folia', 'Sponge', 'Fabric'];
/** The variant of a server with its own .jar. */
export const OWN_JAR = 'custom';
export const hasOwnJar = (server?: { variant: string | null }) => server?.variant === OWN_JAR;

/** Geyser needs Minecraft 1.20.5 or newer. */
export function takesGeyser(version: string): boolean {
  const [major = 0, minor = 0, patch = 0] = version.split('.').map(Number);
  if ([major, minor, patch].some(Number.isNaN)) return false;
  return major > 1 || minor > 20 || (minor === 20 && patch >= 5);
}
