// Relay mínimo DESECHABLE de Fase 0-B. Solo almacena claves públicas y blobs
// cifrados por sala, en memoria. Registra únicamente metadatos (sala, tipo,
// tamaño, hora): nunca el contenido de los mensajes, que no conoce en claro.
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const PUERTO = Number(process.env.PORT ?? 8780);
// HOST=0.0.0.0 expone el relay en la LAN (para abrir /movil desde el teléfono en
// la misma Wi-Fi). Por defecto solo escucha en loopback.
const HOST = process.env.HOST ?? '127.0.0.1';
const MOVIL_HTML = readFileSync(join(dirname(fileURLToPath(import.meta.url)), 'movil.html'), 'utf8');
const salas = new Map();

function sala(id) {
  if (!salas.has(id)) salas.set(id, { claves: {}, mensajes: [] });
  return salas.get(id);
}

function leerCuerpo(req) {
  return new Promise((resolve, reject) => {
    const trozos = [];
    let total = 0;
    req.on('data', (t) => {
      total += t.length;
      if (total > 65536) { reject(new Error('cuerpo demasiado grande')); req.destroy(); }
      trozos.push(t);
    });
    req.on('end', () => resolve(Buffer.concat(trozos).toString('utf8')));
    req.on('error', reject);
  });
}

const servidor = createServer(async (req, res) => {
  const url = new URL(req.url, 'http://relay');
  const partes = url.pathname.split('/').filter(Boolean);
  const responder = (codigo, datos) => {
    res.writeHead(codigo, { 'content-type': 'application/json' });
    res.end(JSON.stringify(datos));
  };
  try {
    if (req.method === 'GET' && url.pathname === '/salud') return responder(200, { ok: true });
    if (req.method === 'GET' && url.pathname === '/movil') {
      res.writeHead(200, { 'content-type': 'text/html; charset=utf-8' });
      return res.end(MOVIL_HTML);
    }
    if (partes[0] !== 'salas' || partes.length !== 3) return responder(404, { error: 'ruta no encontrada' });
    const s = sala(partes[1]);

    if (req.method === 'POST' && partes[2] === 'claves') {
      const cuerpo = JSON.parse(await leerCuerpo(req));
      if (typeof cuerpo.quien !== 'string' || typeof cuerpo.clavePublica !== 'string') return responder(400, { error: 'formato de clave inválido' });
      s.claves[cuerpo.quien] = cuerpo.clavePublica;
      console.log(`[relay] ${new Date().toISOString()} sala=${partes[1]} clave qu=${cuerpo.quien} bytes=${cuerpo.clavePublica.length}`);
      return responder(201, { ok: true });
    }
    if (req.method === 'GET' && partes[2] === 'claves') return responder(200, s.claves);

    if (req.method === 'POST' && partes[2] === 'mensajes') {
      const cuerpo = JSON.parse(await leerCuerpo(req));
      if (typeof cuerpo.de !== 'string' || typeof cuerpo.blob !== 'string') return responder(400, { error: 'formato de mensaje inválido' });
      s.mensajes.push({ de: cuerpo.de, blob: cuerpo.blob });
      console.log(`[relay] ${new Date().toISOString()} sala=${partes[1]} mensaje de=${cuerpo.de} bytes=${cuerpo.blob.length}`);
      return responder(201, { ok: true });
    }
    if (req.method === 'GET' && partes[2] === 'mensajes') return responder(200, s.mensajes);

    return responder(404, { error: 'ruta no encontrada' });
  } catch (e) {
    return responder(400, { error: e.message });
  }
});

servidor.listen(PUERTO, HOST, () => {
  console.log(`[relay] escuchando en http://${HOST}:${PUERTO} (movil en /movil?sala=fase0-lan)`);
});
