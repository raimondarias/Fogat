import arclightIcon from './assets/software/arclight.svg?url';
import bedrockIcon from './assets/software/bedrock.svg?url';
import altayIcon from './assets/software/altay.svg?url';
import chorusIcon from './assets/software/chorus.svg?url';
import endstoneIcon from './assets/software/endstone.svg?url';
import fabricIcon from './assets/software/fabric.svg?url';
import foliaIcon from './assets/software/folia.svg?url';
import forgeIcon from './assets/software/forge.svg?url';
import horizonIcon from './assets/software/horizon.svg?url';
import leafIcon from './assets/software/leaf.svg?url';
import neoforgeIcon from './assets/software/neoforge.svg?url';
import paperIcon from './assets/software/paper.svg?url';
import purpurIcon from './assets/software/purpur.svg?url';
import quiltIcon from './assets/software/quilt.svg?url';
import soulshaleIcon from './assets/software/soulshale.svg?url';
import spigotIcon from './assets/software/spigot.svg?url';
import spongeIcon from './assets/software/sponge.svg?url';
import vanillaIcon from './assets/software/vanilla.svg?url';

const icons: Record<string, string> = {
  Vanilla: vanillaIcon,
  Bedrock: bedrockIcon,
  Endstone: endstoneIcon,
  Altay: altayIcon,
  Chorus: chorusIcon,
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
  Horizon: horizonIcon,
};

/** Fogat's own pixel icon for each software, shown beside its name. */
export function softwareIcon(kind: string): string | undefined {
  return icons[kind];
}
