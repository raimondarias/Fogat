import arclightIcon from './assets/software/arclight.svg?url';
import bedrockIcon from './assets/software/bedrock.svg?url';
import fabricIcon from './assets/software/fabric.png';
import foliaIcon from './assets/software/folia.svg?url';
import forgeIcon from './assets/software/forge.png';
import leafIcon from './assets/software/leaf.svg?url';
import neoforgeIcon from './assets/software/neoforge.png';
import paperIcon from './assets/software/paper.png';
import purpurIcon from './assets/software/purpur.png';
import quiltIcon from './assets/software/quilt.png';
import soulshaleIcon from './assets/software/soulshale.svg?url';
import spigotIcon from './assets/software/spigot.svg?url';
import spongeIcon from './assets/software/sponge.svg?url';
import vanillaIcon from './assets/software/vanilla.png';

const icons: Record<string, string> = {
  Vanilla: vanillaIcon,
  Bedrock: bedrockIcon,
  Paper: paperIcon,
  Purpur: purpurIcon,
  Leaf: leafIcon,
  Arclight: arclightIcon,
  Spigot: spigotIcon,
  Folia: foliaIcon,
  Sponge: spongeIcon,
  Fabric: fabricIcon,
  Forge: forgeIcon,
  NeoForge: neoforgeIcon,
  Quilt: quiltIcon,
  Soulshale: soulshaleIcon,
};

/** Local software icon (from mcjars.app type icons) shown beside its name. */
export function softwareIcon(kind: string): string | undefined {
  return icons[kind];
}
