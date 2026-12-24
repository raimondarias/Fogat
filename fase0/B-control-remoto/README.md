# Fase 0-B — Control remoto (spike desechable)

Una PC y un móvil intercambian un mensaje cifrado a través de un relay mínimo.
El relay solo guarda claves públicas y blobs cifrados; nunca ve el texto claro.

## Ejecutar la prueba local

```sh
node prueba.mjs
```

Arranca tres procesos separados — `relay.mjs`, `pc.mjs`, `movil.mjs` — que solo
se comunican a través del relay, y comprueba que:

1. El móvil descifra el mensaje que cifró la PC.
2. La PC descifra la respuesta del móvil.
3. Ni los blobs del relay ni su registro contienen el texto claro.

Cifrado de esta prueba: ECDH P-256 + HKDF-SHA256 + AES-256-GCM con la crypto
nativa de Node/WebCrypto (P-256 porque todos los navegadores móviles lo
soportan; X25519 no). **Es un spike desechable**: sirve para probar el camino
por el relay, no es el diseño de la Fase 5, que usará una librería conocida del
protocolo Noise (ver `PLAN.md`). No reutilizar este código como base de
`fogat-remote`.

## Cliente móvil real en el navegador + prueba por la LAN

```sh
node prueba-web.mjs
```

El relay sirve `movil.html` en `/movil` y ya escucha en `0.0.0.0` si se lanza
con `HOST=0.0.0.0`. `prueba-web.mjs` comprueba, con un cliente WebCrypto
calcado de esa página, que la PC en Node y el navegador se entienden por la IP
de la LAN (no por loopback) y que el relay sigue sin ver el texto claro.
`movil.html` en sí **no** se ha ejecutado en un navegador real todavía.

Para probarlo en tu teléfono (misma Wi-Fi, aún no «redes distintas»):

```sh
HOST=0.0.0.0 SALA=fase0-lan node relay.mjs &
SALA=fase0-lan MENSAJE_PC="consola: prueba desde el móvil" node pc.mjs &
```

y en el móvil abrir `http://<IP-de-la-PC-en-tu-LAN>:8780/movil?sala=fase0-lan`.

## Lo que aún falta para dar B por buena

PC y móvil en **redes distintas de verdad** (móvil con datos, fuera de la
Wi-Fi de casa): eso exige un relay alcanzable desde internet, para lo que hace
falta un túnel o un despliegue con cuenta/dominio — esta Mac está tras NAT
(192.168.100.x), sin Docker, Tailscale ni ngrok/cloudflared disponibles. Sin
eso, el criterio de salida de la Fase 0 («el móvil recibe una línea de consola
por datos») no se da por cumplido.
