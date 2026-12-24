// Preflight de Fase 0-A para ejecutar EN EL PC donde correrá el servidor
// oficial de Bedrock (Windows o Linux). No descarga nada ni acepta licencias.
// Uso: node comprobar-requisitos.mjs [ruta/server.properties]
// Salida: 0 = todo presente · 1 = falta algo o plataforma no soportada
import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

let fallos = 0;
const bien = (m) => console.log(`OK      ${m}`);
const falta = (m) => { fallos++; console.log(`FALTA   ${m}`); };

if (process.platform === 'win32' || process.platform === 'linux') {
  bien(`plataforma soportada: ${process.platform}`);
} else {
  falta(`esta plataforma (${process.platform}) NO soporta el servidor oficial de Bedrock; ejecútame en Windows o Linux`);
}

const buscador = process.platform === 'win32' ? 'where' : 'which';
const playit = spawnSync(buscador, ['playit'], { encoding: 'utf8' });
if (playit.status === 0 && playit.stdout.trim()) bien(`playit encontrado: ${playit.stdout.trim().split(/\r?\n/)[0]}`);
else falta('playit no está en el PATH: instálalo y vincúlalo con tu cuenta (paso manual, ver CHECKLIST.md)');

const dirServidor = process.argv[2] ? dirname(process.argv[2]) : process.cwd();
if (existsSync(join(dirServidor, 'bedrock_server'))) bien(`bedrock_server presente en ${dirServidor}`);
else if (existsSync(join(dirServidor, 'bedrock_server.exe'))) bien(`bedrock_server.exe presente en ${dirServidor}`);
else falta(`no se ve el ejecutable del servidor oficial en ${dirServidor} (descárgalo y acepta TÚ su licencia)`);

if (process.argv[2]) {
  const verificador = join(dirname(fileURLToPath(import.meta.url)), 'verificar-config.mjs');
  const r = spawnSync(process.execPath, [verificador, process.argv[2]], { encoding: 'utf8' });
  process.stdout.write(r.stdout ?? '');
  if (r.status === 0) bien('server.properties válido y sin placeholders');
  else falta(`server.properties no listo (el verificador salió con ${r.status}; rellena fase0/A-bedrock-playit/resultados.md solo con lo observado)`);
} else {
  console.log('INFO    pasa la ruta de un server.properties como argumento para validarlo aquí también');
}

console.log(fallos === 0 ? '\nPREFLIGHT: LISTO para la prueba manual' : `\nPREFLIGHT: ${fallos} cosas pendientes antes de la prueba manual`);
process.exit(fallos === 0 ? 0 : 1);
