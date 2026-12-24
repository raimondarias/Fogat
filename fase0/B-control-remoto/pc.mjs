// Cliente "PC" del spike: publica su clave pública, espera la del móvil,
// cifra un mensaje de consola y espera la respuesta cifrada. Proceso separado
// del móvil y del relay: solo se comunica a través del relay.
import { cifrar, claveCompartida, descifrar, generarPar, leerClaves, leerMensajes, publicarClave, publicarMensaje, esperarHasta } from './comun.mjs';

const MENSAJE = process.env.MENSAJE_PC ?? 'fase0-consola: un jugador se ha conectado';

try {
  const par = generarPar();
  await publicarClave('pc', par.publicaB64);

  const claves = await esperarHasta(async () => {
    const c = await leerClaves();
    return c.movil ? c : null;
  }, 'la clave pública del móvil');

  const clave = claveCompartida(par.privada, claves.movil);
  await publicarMensaje('pc', cifrar(clave, MENSAJE));
  console.log(`[pc] mensaje cifrado enviado al relay (${MENSAJE.length} caracteres en claro, solo para este proceso)`);

  const respuestaBlob = await esperarHasta(async () => {
    const mensajes = await leerMensajes();
    return mensajes.find((m) => m.de === 'movil')?.blob ?? null;
  }, 'la respuesta del móvil');

  const respuesta = descifrar(clave, respuestaBlob);
  console.log(`[pc] respuesta descifrada del móvil: ${respuesta}`);
  process.exit(respuesta.startsWith('fase0-movil: recibido') ? 0 : 1);
} catch (e) {
  console.error(`[pc] ERROR ${e.message}`);
  process.exit(1);
}
