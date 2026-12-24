# Fase 0 — Probar lo arriesgado

Dos pruebas pequeñas y desechables, antes de construir nada (ver `PLAN.md`).

| Prueba | Qué es | Estado |
|---|---|---|
| A. Bedrock por playit.gg | Túneles TCP 19132 + UDP 19140 con NetherNet, entrada desde móvil con datos | **Pendiente de prueba manual** — ver `A-bedrock-playit/CHECKLIST.md` y ejecutar `comprobar-requisitos.mjs` en el PC Windows/Linux de la prueba. Requiere cuenta de playit.gg, un móvil fuera del Wi-Fi de casa y una segunda persona. No se ha ejecutado: no se inventan resultados. |
| B. Control remoto | Mensaje cifrado de extremo a extremo a través de un relay mínimo | **Automatizado en local y por LAN, con cliente móvil real en el navegador** (`movil.html`, vía `prueba-web.mjs`) — ver `B-control-remoto/README.md`. **Aún no** probado con PC y móvil en redes distintas de verdad ni `movil.html` en un navegador real: eso exige un relay alcanzable desde internet (túnel o despliegue con cuenta). |

## Criterio de salida de la fase

> Dos personas juegan en Bedrock desde fuera de casa y el móvil recibe una línea de consola por datos. Si A falla, Bedrock sale primero solo para red local.

Ninguna de las dos mitades está cumplida todavía. La Fase 1 no empieza hasta cumplirlo o hasta decisión expresa de cambiar el plan.

## Reglas al registrar resultados

- Anotar solo resultados observados, con fecha y quién probó.
- Nunca anotar tokens, claves ni códigos de emparejado (ver `CLAUDE.md`).
