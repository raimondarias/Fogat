# Componentes copiados de Orbiont

Copia verbatim desde `https://github.com/XeroHost/orbiont` (clon de consulta
fuera de este repo, commit `7d1a2e0755d10bba79b13928dd9d20d5d7307759`).
Sin modificaciones; los `LICENSE` y `COPYING.md` de cada paquete se conservan.

- `src/components/base/buttons/Button.vue`
- `src/components/base/buttons/ButtonFrame.vue`
- `src/components/base/buttons/types.ts`
- `src/components/base/inputs/Input.vue`
- `src/components/base/inputs/InputFrame.vue`
- `src/components/base/inputs/InputClearButton.vue`
- `src/components/base/inputs/types.ts`

De `packages/assets` solo se copiaron los iconos SVG que usan estos componentes
y las pantallas (la lista es la carpeta `packages/assets/icons`), exportados
desde su `index.ts`. Nada del launcher (cuentas, skins, instancias).

Escrito por Fogat, no copiado: `src/utils/use-anchored-teleport.ts`, un
sustituto mínimo para que los tipos de los componentes copiados compilen.

## Adaptado en `apps/desktop-frontend`

Fogat no usa las utilidades de Orbiont (i18n, modales, avisos), así que estas
piezas se reescribieron a partir de su aspecto y comportamiento:

- `src/editor-theme.css`: copia de `packages/assets/styles/ace.css` con los nombres de Fogat.
- `src/ace.ts` y `src/components/CodeEditor.vue`: de `ace-loader.ts`, `FileEditor.vue` y `EditorFindReplace.vue`.
- `src/components/FloatingBar.vue` y `SaveBar.vue`: de `FloatingActionBar.vue` y `UnsavedChangesPopup.vue`.
- `src/components/Select.vue` y `MenuButton.vue`: de `Combobox.vue` y `TeleportOverflowMenu.vue`.
- `src/components/FilterPills.vue` y la tabla de `src/views/server/FilesTab.vue`: de `FilterPills.vue` y `files-tab`.
- `src/components/ContentBrowser.vue`, `FilterGroup.vue`, `FilterOption.vue` y `PageButtons.vue`: de `browse-tab`, `SearchSidebarFilter.vue` y `Pagination.vue`.
- `src/components/ModalWindow.vue` y `SettingsWindow.vue`: de `NewModal.vue` y `TabbedModal.vue`.

El editor usa `ace-builds` (BSD-3-Clause, compatible con GPL-3.0).
