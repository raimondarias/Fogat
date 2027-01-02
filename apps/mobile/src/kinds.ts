/** What the types of server have in common, like in the app of the PC. */
export const isBedrock = (kind: string) => ['Bedrock', 'Endstone', 'Altay', 'Chorus'].includes(kind);
/** With Mojang's own server inside: its licence comes before the download. */
export const isMojangs = (kind: string) => kind === 'Bedrock' || kind === 'Endstone';
/** One program, no Java: no memory to choose. */
export const isNative = (kind: string) => isBedrock(kind) || ['Soulshale', 'Horizon'].includes(kind);
/** Whether the files of one are of any use to the other. */
export const canShareFiles = (from: string, to: string) => from === to || (isMojangs(from) && isMojangs(to)) || (!isBedrock(from) && !isBedrock(to));
