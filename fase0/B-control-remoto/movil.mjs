// Cliente "móvil" (simulado) del spike: publica su clave pública, espera la de
// la PC, descifra el mensaje que llega por el relay y responde cifrado.
// En la prueba real este papel lo cumpliría un teléfono en otra red.
import { cifrar, claveCompartida, descifrar, generarPar, leerClaves, leerMensajes, publicarClave, publicarMensaje, esperarHasta } from './comun.mjs';

try {
  const par = generarPar();
  await publicarClave('movil', par.publicaB64);

  const claves = await esperarHasta(async () => {
    const c = await leerClaves();
    return c.pc ? c : null;
  }, 'la clave pública de la PC');

  const clave = claveCompartida(par.privada, claves.pc);

  const blob = await esperarHasta(async () => {
    const mensajes = await leerMensajes();
    return mensajes.find((m) => m.de === 'pc')?.blob ?? null;
  }, 'el primer mensaje de la PC');

  const texto = descifrar(clave, blob);
  console.log(`[movil] mensaje descifrado de la PC: ${texto}`);
  await publicarMensaje('movil', cifrar(clave, `fase0-movil: recibido "${texto}"`));
  process.exit(0);
} catch (e) {
  console.error(`[movil] ERROR ${e.message}`);
  process.exit(1);
}
