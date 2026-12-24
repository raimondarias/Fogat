// Orquestador desechable de Fase 0-B.
// Arranca relay, PC y móvil como procesos separados (solo se hablan vía relay),
// y comprueba: 1) el móvil descifra lo que la PC cifró, 2) la PC descifra la
// respuesta, 3) ni el registro ni los blobs del relay contienen el texto claro.
// Uso: node prueba.mjs   (sale 0 si todo pasa, 1 si algo falla)
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:net';
import { fileURLToPath } from 'node:url';
import { dirname, join } from 'node:path';

const dir = dirname(fileURLToPath(import.meta.url));
const token = `secreto-fase0-${randomBytes(6).toString('hex')}`;
const MENSAJE = `consola: jugador conectado ${token}`;
const sala = `fase0-${randomBytes(4).toString('hex')}`;

function puertoLibre() {
  return new Promise((resolve, reject) => {
    const s = createServer();
    s.on('error', reject);
    s.listen(0, '127.0.0.1', () => { const p = s.address().port; s.close(() => resolve(p)); });
  });
}

function lanzar(script, env) {
  const hijo = spawn(process.execPath, [join(dir, script)], {
    env: { ...process.env, ...env }, stdio: ['ignore', 'pipe', 'pipe'],
  });
  let salida = '';
  hijo.stdout.on('data', (d) => { salida += d; process.stdout.write(`  ${d}`); });
  hijo.stderr.on('data', (d) => { salida += d; process.stderr.write(`  ${d}`); });
  const fin = new Promise((resolve) => hijo.on('exit', (codigo) => resolve(codigo)));
  return { hijo, fin, salida: () => salida };
}

let relay;
let fallos = 0;
const comprobar = (cond, mensaje) => { console.log(`${cond ? 'OK  ' : 'FALLO'} ${mensaje}`); if (!cond) fallos++; };

try {
  const puerto = await puertoLibre();
  const urlRelay = `http://127.0.0.1:${puerto}`;
  console.log(`[prueba] relay en ${urlRelay}, sala ${sala}`);
  relay = lanzar('relay.mjs', { PORT: String(puerto) });

  const sana = await (async () => {
    const limite = Date.now() + 10000;
    while (Date.now() < limite) {
      try { const r = await fetch(`${urlRelay}/salud`); if (r.ok) return true; } catch { /* aún no escucha */ }
      await new Promise((r) => setTimeout(r, 100));
    }
    return false;
  })();
  comprobar(sana, 'el relay arranca y responde');
  if (!sana) throw new Error('relay no disponible');

  const envComun = { RELAY_URL: urlRelay, SALA: sala };
  const pc = lanzar('pc.mjs', { ...envComun, MENSAJE_PC: MENSAJE });
  const movil = lanzar('movil.mjs', envComun);
  const [codPc, codMovil] = await Promise.all([
    Promise.race([pc.fin, new Promise((r) => setTimeout(() => r('timeout'), 20000))]),
    Promise.race([movil.fin, new Promise((r) => setTimeout(() => r('timeout'), 20000))]),
  ]);
  comprobar(codMovil === 0, 'el móvil descifró el mensaje de la PC y respondió');
  comprobar(codPc === 0, 'la PC descifró la respuesta del móvil');
  comprobar(movil.salida().includes(MENSAJE), 'el texto que leyó el móvil es el que cifró la PC');

  const mensajes = await (await fetch(`${urlRelay}/salas/${sala}/mensajes`)).json();
  comprobar(mensajes.length === 2, `el relay transportó 2 mensajes (hay ${mensajes.length})`);
  const blobsEnClaro = mensajes.some((m) => Buffer.from(m.blob, 'base64').includes(token));
  comprobar(!blobsEnClaro, 'ningún blob del relay contiene el texto claro');
  comprobar(!relay.salida().includes(token), 'el registro del relay no contiene el texto claro');
} catch (e) {
  console.error(`FALLO ${e.message}`);
  fallos++;
} finally {
  relay?.hijo.kill('SIGTERM');
}

console.log(fallos === 0 ? '\nPRUEBA B (núcleo local): PASA' : `\nPRUEBA B (núcleo local): FALLAN ${fallos} comprobaciones`);
console.log('Nota: esto NO prueba aún PC y móvil en redes distintas; ver README.md.');
process.exit(fallos === 0 ? 0 : 1);
