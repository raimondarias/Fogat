# Components copied from Orbiont

Copied from `https://github.com/XeroHost/orbiont` (a clone kept outside this
repo, commit `7d1a2e0755d10bba79b13928dd9d20d5d7307759`). Each package keeps
its `LICENSE` and `COPYING.md`. Unmodified except for what is listed below.

- `src/components/base/buttons/Button.vue`
- `src/components/base/buttons/ButtonFrame.vue`
- `src/components/base/buttons/types.ts`
- `src/components/base/inputs/Input.vue`
- `src/components/base/inputs/InputFrame.vue`
- `src/components/base/inputs/InputClearButton.vue`
- `src/components/base/inputs/types.ts`

`ButtonFrame.vue`, `Input.vue` and `InputClearButton.vue` change the size of the
icons and the padding of the buttons. In `ButtonFrame.vue` and `InputFrame.vue`
the focus is a thin line instead of a ring.

From `packages/assets`, only the SVG icons that these components and the screens
use were copied (the list is the folder `packages/assets/icons`), exported from
its `index.ts`. Nothing from the launcher (accounts, skins, instances).

Written by Fogat, not copied: `src/utils/use-anchored-teleport.ts`, a minimal
replacement so that the types of the copied components compile.

## Adapted in `apps/desktop-frontend`

Fogat does not use Orbiont's utilities (i18n, modals, notices), so these pieces
were rewritten from their look and behaviour:

- `src/editor-theme.css`: the selectors of `packages/assets/styles/ace.css`, with the colours of the VS Code editor (Monaco).
- `src/ace.ts` and `src/components/CodeEditor.vue`: from `ace-loader.ts`, `FileEditor.vue` and `EditorFindReplace.vue`.
- `src/components/FloatingBar.vue` and `SaveBar.vue`: from `FloatingActionBar.vue` and `UnsavedChangesPopup.vue`.
- `src/components/Select.vue` and `MenuButton.vue`: from `Combobox.vue` and `TeleportOverflowMenu.vue`.
- `src/components/FilterPills.vue` and the table of `src/views/server/FilesTab.vue`: from `FilterPills.vue` and `files-tab`.
- `src/components/ContentBrowser.vue`, `FilterGroup.vue`, `FilterOption.vue` and `PageButtons.vue`: from `browse-tab`, `SearchSidebarFilter.vue` and `Pagination.vue`.
- `src/App.vue`, `TopBar.vue` and `ServerSwitcher.vue`: from the frame of `App.vue`, `NavButton.vue`, `Breadcrumbs.vue` and `MinecraftEditionSelector.vue`.
- The cards of `ContentBrowser.vue`: from `ProjectCard.vue`. `TabBar.vue`: from `NavTabs.vue`.
- `src/styles.css`: the background and text tones of `variables.scss`.
- `src/components/ModalWindow.vue` and `SettingsWindow.vue`: from `NewModal.vue` and `TabbedModal.vue`.

The editor uses `ace-builds` (BSD-3-Clause, compatible with GPL-3.0).
