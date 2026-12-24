# Fase 0-A — Bedrock por playit.gg (prueba manual)

El servidor oficial de Bedrock usa ahora NetherNet: la conexión empieza por TCP
y el juego va por UDP. Hay que anunciarle la dirección pública del túnel, así
que un túnel solo UDP no basta.

## Antes de empezar

- [ ] En ese PC Windows/Linux, ejecutar `node comprobar-requisitos.mjs ruta/al/server.properties`:
  debe decir `PREFLIGHT: LISTO`. No descarga nada ni acepta licencias por ti.
- [ ] Un PC con Windows o Linux para el servidor oficial (en macOS el servidor
  oficial solo funciona en Windows y Linux; esta Mac no sirve para esta mitad).
- [ ] Cuenta de playit.gg (gratuita para la prueba). **Los límites de la cuenta
  gratuita se anotan en `resultados.md`, no se dan por supuestos.**
- [ ] Servidor oficial de Bedrock descargado y **su licencia aceptada por la
  persona**, nunca por un programa en su nombre.
- [ ] `server.properties` a partir de `server.properties.plantilla`, con la
  dirección pública del túnel UDP ya sustituida. Comprobar con:
  `node verificar-config.mjs ruta/al/server.properties` → sin `ERROR` ni placeholders.
- [ ] Un móvil con Bedrock y datos móviles, y una segunda persona con otro
  dispositivo para la prueba de dos jugadores.

## Pasos

1. [ ] Crear a mano en playit.gg un túnel **TCP** hacia el `server-port` (19132).
2. [ ] Crear un túnel **UDP** hacia el puerto de juego (19140).
3. [ ] Probar el destino del túnel UDP con `127.0.0.1` y, si entra alguien o
   falla, repetir apuntando a la **IP local de la PC**. Anotar cuál funcionó.
4. [ ] Entrar desde el móvil con **datos, fuera del Wi-Fi de casa**.
5. [ ] Comprobar si dos jugadores pueden compartir el mismo puerto UDP público.
6. [ ] Anotar los límites observados de la cuenta gratuita de playit.gg
   (puertos, ancho de banda, tiempo, jugadores…): solo lo observado.

## Resultado

Rellenar `resultados.md`. Si A falla, Bedrock sale primero solo para red local
(decisión del plan). No dar la prueba por buena sin los pasos 4 y 5 hechos.
