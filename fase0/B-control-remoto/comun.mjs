// Común del spike de Fase 0-B. DESECHABLE: no reutilizar como diseño de fogat-remote.
// Cifrado de la prueba: ECDH P-256 + HKDF-SHA256 + AES-256-GCM (crypto nativa de
// Node/WebCrypto), solo para comprobar que un mensaje cifrado puede cruzar un
// relay que nunca ve el texto. P-256 en vez de X25519 porque WebCrypto lo
// soporta en todos los navegadores móviles; X25519 no.
import { createCipheriv, createDecipheriv, createPublicKey, diffieHellman, generateKeyPairSync, hkdfSync, randomBytes } from 'node:crypto';

export const RELAY_URL = process.env.RELAY_URL ?? 'http://127.0.0.1:8780';
export const SALA = process.env.SALA ?? 'fase0';

export function generarPar() {
  const { publicKey, privateKey } = generateKeyPairSync('ec', { namedCurve: 'prime256v1' });
  return {
    privada: privateKey,
    publicaB64: publicKey.export({ type: 'spki', format: 'der' }).toString('base64'),
  };
}

export function claveCompartida(parPrivada, publicaAjenaB64) {
  const publicaAjena = createPublicKey({ key: Buffer.from(publicaAjenaB64, 'base64'), format: 'der', type: 'spki' });
  const secreto = diffieHellman({ privateKey: parPrivada, publicKey: publicaAjena });
  return Buffer.from(hkdfSync('sha256', secreto, Buffer.from(SALA), 'fogat-fase0-spike-v1', 32));
}

export function cifrar(clave, texto) {
  const iv = randomBytes(12);
  const cipher = createCipheriv('aes-256-gcm', clave, iv);
  cipher.setAAD(Buffer.from(SALA));
  const cifrado = Buffer.concat([cipher.update(texto, 'utf8'), cipher.final()]);
  return Buffer.concat([iv, cipher.getAuthTag(), cifrado]).toString('base64');
}

export function descifrar(clave, blobB64) {
  const datos = Buffer.from(blobB64, 'base64');
  const decipher = createDecipheriv('aes-256-gcm', clave, datos.subarray(0, 12));
  decipher.setAAD(Buffer.from(SALA));
  decipher.setAuthTag(datos.subarray(12, 28));
  return Buffer.concat([decipher.update(datos.subarray(28)), decipher.final()]).toString('utf8');
}

export async function esperarHasta(fn, descripcion, timeoutMs = 10000) {
  const limite = Date.now() + timeoutMs;
  let ultimoError;
  while (Date.now() < limite) {
    try {
      const valor = await fn();
      if (valor) return valor;
    } catch (e) { ultimoError = e; }
    await new Promise((r) => setTimeout(r, 100));
  }
  throw new Error(`tiempo agotado esperando: ${descripcion}${ultimoError ? ` (${ultimoError.message})` : ''}`);
}

export async function publicarClave(quien, publicaB64) {
  const res = await fetch(`${RELAY_URL}/salas/${SALA}/claves`, {
    method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ quien, clavePublica: publicaB64 }),
  });
  if (!res.ok) throw new Error(`relay rechazó la clave de ${quien}: HTTP ${res.status}`);
}

export async function leerClaves() {
  const res = await fetch(`${RELAY_URL}/salas/${SALA}/claves`);
  if (!res.ok) throw new Error(`relay no devolvió claves: HTTP ${res.status}`);
  return res.json();
}

export async function publicarMensaje(de, blob) {
  const res = await fetch(`${RELAY_URL}/salas/${SALA}/mensajes`, {
    method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ de, blob }),
  });
  if (!res.ok) throw new Error(`relay rechazó el mensaje de ${de}: HTTP ${res.status}`);
}

export async function leerMensajes() {
  const res = await fetch(`${RELAY_URL}/salas/${SALA}/mensajes`);
  if (!res.ok) throw new Error(`relay no devolvió mensajes: HTTP ${res.status}`);
  return res.json();
}
