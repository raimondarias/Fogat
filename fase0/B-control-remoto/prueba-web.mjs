// Prueba de interoperabilidad Node-PC <-> cliente WebCrypto (la misma lógica
// que movil.html en un teléfono), con el relay alcanzado por la IP de la LAN
// en vez de por loopback. Uso: node prueba-web.mjs (0 = pasa, 1 = falla).
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:net';
import { networkInterfaces } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const dir = dirname(fileURLToPath(import.meta.url));

function ipLan() {
  for (const ifaces of Object.values(networkInterfaces())) {
    for (const i of ifaces ?? []) if (i.family === 'IPv4' && !i.internal) return i.address;
  }
  return null;
}
function puertoLibre() {
  return new Promise((resolve, reject) => {
    const s = createServer();
    s.on('error', reject);
    s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => resolve(p)); });
  });
}
const esperar = async (fn, timeoutMs = 15000) => {
  const limite = Date.now() + timeoutMs;
  while (Date.now() < limite) { const v = await fn().catch(() => null); if (v) return v; await new Promise((r) => setTimeout(r, 150)); }
  return null;
};
const aB64 = (bytes) => Buffer.from(bytes).toString('base64');
const deB64 = (s) => new Uint8Array(Buffer.from(s, 'base64'));

let fallos = 0;
const comprobar = (cond, m) => { console.log(`${cond ? 'OK  ' : 'FALLO'} ${m}`); if (!cond) fallos++; };

const lan = ipLan();
if (!lan) { console.error('FALLO esta máquina no tiene IP de LAN pública detectable'); process.exit(1); }

const puerto = await puertoLibre();
const urlRelay = `http://${lan}:${puerto}`;
const sala = `fase0-web-${randomBytes(4).toString('hex')}`;
const token = `secreto-web-${randomBytes(6).toString('hex')}`;
const MENSAJE = `consola: jugador conectado ${token}`;
console.log(`[prueba-web] relay por LAN en ${urlRelay}, sala ${sala}`);

const relay = spawn(process.execPath, [join(dir, 'relay.mjs')], {
  env: { ...process.env, PORT: String(puerto), HOST: '0.0.0.0' }, stdio: ['ignore', 'pipe', 'pipe'],
});
let logRelay = '';
relay.stdout.on('data', (d) => { logRelay += d; process.stdout.write(`  ${d}`); });
relay.stderr.on('data', (d) => process.stderr.write(`  ${d}`));

try {
  const sana = await esperar(async () => (await fetch(`${urlRelay}/salud`)).ok);
  comprobar(Boolean(sana), 'el relay en 0.0.0.0 responde por la IP de la LAN');
  if (!sana) throw new Error('relay no alcanzable por la LAN');

  const sirveMovil = await esperar(async () => {
    const r = await fetch(`${urlRelay}/movil?sala=${sala}`);
    return r.ok && (await r.text()).includes('Fase 0');
  });
  comprobar(Boolean(sirveMovil), 'el relay sirve movil.html en /movil');

  const pc = spawn(process.execPath, [join(dir, 'pc.mjs')], {
    env: { ...process.env, RELAY_URL: urlRelay, SALA: sala, MENSAJE_PC: MENSAJE }, stdio: ['ignore', 'pipe', 'pipe'],
  });
  let logPc = '';
  pc.stdout.on('data', (d) => { logPc += d; process.stdout.write(`  ${d}`); });
  pc.stderr.on('data', (d) => process.stderr.write(`  ${d}`));
  const finPc = new Promise((r) => pc.on('exit', r));

  // Papel "móvil" con WebCrypto, calcado de movil.html (sin DOM ni fetch de página).
  const subtle = globalThis.crypto.subtle;
  const par = await subtle.generateKey({ name: 'ECDH', namedCurve: 'P-256' }, false, ['deriveBits']);
  const publica = new Uint8Array(await subtle.exportKey('spki', par.publicKey));
  await fetch(`${urlRelay}/salas/${sala}/claves`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ quien: 'movil', clavePublica: aB64(publica) }) });
  const claves = await esperar(async () => { const c = await (await fetch(`${urlRelay}/salas/${sala}/claves`)).json(); return c.pc ? c : null; });
  comprobar(Boolean(claves), 'la PC (Node) publicó su clave P-256 y el cliente WebCrypto la leyó por la LAN');
  const publicaPc = await subtle.importKey('spki', deB64(claves.pc), { name: 'ECDH', namedCurve: 'P-256' }, false, []);
  const secreto = await subtle.deriveBits({ name: 'ECDH', public: publicaPc }, par.privateKey, 256);
  const material = await subtle.importKey('raw', secreto, 'HKDF', false, ['deriveKey']);
  const clave = await subtle.deriveKey({ name: 'HKDF', hash: 'SHA-256', salt: new TextEncoder().encode(sala), info: new TextEncoder().encode('fogat-fase0-spike-v1') }, material, { name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
  const blob = await esperar(async () => { const ms = await (await fetch(`${urlRelay}/salas/${sala}/mensajes`)).json(); return ms.find((m) => m.de === 'pc')?.blob ?? null; });
  comprobar(Boolean(blob), 'llegó el mensaje cifrado de la PC a través del relay');
  const datos = deB64(blob);
  const aad = new TextEncoder().encode(sala); // Node cifra con setAAD(sala)
  const claro = await subtle.decrypt({ name: 'AES-GCM', iv: datos.subarray(0, 12), additionalData: aad }, clave, new Uint8Array([...datos.subarray(28), ...datos.subarray(12, 28)]));
  const texto = new TextDecoder().decode(claro);
  comprobar(texto === MENSAJE, 'el cliente WebCrypto descifró el mensaje cifrado por Node (interoperabilidad)');
  const respuesta = `fase0-movil: recibido "${texto}"`;
  const iv = globalThis.crypto.getRandomValues(new Uint8Array(12));
  const cifrado = new Uint8Array(await subtle.encrypt({ name: 'AES-GCM', iv, additionalData: aad }, clave, new TextEncoder().encode(respuesta)));
  const blobResp = aB64(new Uint8Array([...iv, ...cifrado.subarray(cifrado.length - 16), ...cifrado.subarray(0, cifrado.length - 16)]));
  await fetch(`${urlRelay}/salas/${sala}/mensajes`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ de: 'movil', blob: blobResp }) });

  const codPc = await Promise.race([finPc, new Promise((r) => setTimeout(() => r('timeout'), 15000))]);
  comprobar(codPc === 0, 'la PC descifró la respuesta cifrada con WebCrypto');
  comprobar(logPc.includes(token), 'la respuesta que leyó la PC contiene el mensaje original');
  comprobar(!logRelay.includes(token), 'el registro del relay no contiene el texto claro');
} catch (e) {
  console.error(`FALLO ${e.message}`);
  fallos++;
} finally {
  relay.kill('SIGTERM');
}
console.log(fallos === 0 ? '\nPRUEBA WEB/LAN: PASA' : `\nPRUEBA WEB/LAN: FALLAN ${fallos} comprobaciones`);
console.log('Nota: la LAN no son "redes distintas"; falta el teléfono real y un relay público. movil.html no se ha ejecutado en un navegador real.');
process.exit(fallos === 0 ? 0 : 1);
