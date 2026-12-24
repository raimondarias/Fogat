// Verificador desechable de la plantilla de Fase 0-A. Sin dependencias.
// Uso: node verificar-config.mjs [ruta-al-server.properties.plantilla]
// Salida: 0 = válido sin avisos · 2 = válido pero con placeholders · 1 = error
import { readFileSync } from 'node:fs';

const ruta = process.argv[2] ?? new URL('./server.properties.plantilla', import.meta.url).pathname;
let texto;
try {
  texto = readFileSync(ruta, 'utf8');
} catch (e) {
  console.error(`ERROR no se pudo leer ${ruta}: ${e.message}`);
  process.exit(1);
}

const props = {};
for (const linea of texto.split(/\r?\n/)) {
  const limpia = linea.trim();
  if (!limpia || limpia.startsWith('#')) continue;
  const idx = limpia.indexOf('=');
  if (idx > 0) props[limpia.slice(0, idx).trim()] = limpia.slice(idx + 1).trim();
}

let errores = 0;
let avisos = 0;
const ok = (m) => console.log(`OK      ${m}`);
const error = (m) => { errores++; console.log(`ERROR   ${m}`); };
const aviso = (m) => { avisos++; console.log(`AVISO   ${m}`); };

if (props.transport === 'nethernet') ok('transport=nethernet');
else error(`transport debe ser "nethernet" (actual: ${props.transport ?? 'ausente'})`);

const puerto = Number(props['server-port']);
if (Number.isInteger(puerto) && puerto >= 1 && puerto <= 65535) ok(`server-port=${puerto}`);
else error(`server-port ausente o no válido (actual: ${props['server-port'] ?? 'ausente'})`);

const udp = props['server-udp-ports'];
if (!udp) {
  error('falta server-udp-ports');
} else {
  for (const entrada of udp.split(',').map((s) => s.trim()).filter(Boolean)) {
    if (entrada.includes('IP_PUBLICA') || entrada.includes('PUERTO_PUBLICO')) {
      aviso(`server-udp-ports="${entrada}" contiene placeholders: sustituir por la dirección pública del túnel UDP de playit.gg`);
      continue;
    }
    const m = entrada.match(/^([^:\s]+):(\d+):(\d+)$/);
    if (!m) { error(`server-udp-ports: entrada con formato inesperado "${entrada}" (esperado IP:PUERTO_PUBLICO:19140)`); continue; }
    ok(`server-udp-ports="${entrada}" (destino local :${m[3]})`);
  }
}

console.log(`\n${errores === 0 ? 'Estructura válida' : 'Hay errores'} — avisos: ${avisos}, errores: ${errores}`);
process.exit(errores > 0 ? 1 : avisos > 0 ? 2 : 0);
