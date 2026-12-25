import ace from 'ace-builds';
import type { Ace } from 'ace-builds';

import './editor-theme.css';

// Adapted from Orbiont's ace-loader.ts: each language loads only when needed
// and without background workers, which the app's security policy blocks.
const modes: Record<string, () => Promise<unknown>> = {
  text: () => import('ace-builds/src-noconflict/mode-text'),
  json: () => import('ace-builds/src-noconflict/mode-json5'),
  toml: () => import('ace-builds/src-noconflict/mode-toml'),
  yaml: () => import('ace-builds/src-noconflict/mode-yaml'),
  properties: () => import('ace-builds/src-noconflict/mode-properties'),
  ini: () => import('ace-builds/src-noconflict/mode-ini'),
  sh: () => import('ace-builds/src-noconflict/mode-sh'),
  batchfile: () => import('ace-builds/src-noconflict/mode-batchfile'),
  javascript: () => import('ace-builds/src-noconflict/mode-javascript'),
  markdown: () => import('ace-builds/src-noconflict/mode-markdown'),
  html: () => import('ace-builds/src-noconflict/mode-html'),
  xml: () => import('ace-builds/src-noconflict/mode-xml'),
  css: () => import('ace-builds/src-noconflict/mode-css'),
  log: async () => defineLogMode(),
};

const BY_EXTENSION: Record<string, string> = {
  json: 'json',
  json5: 'json',
  mcmeta: 'json',
  toml: 'toml',
  yml: 'yaml',
  yaml: 'yaml',
  properties: 'properties',
  lang: 'properties',
  conf: 'ini',
  cfg: 'ini',
  ini: 'ini',
  sh: 'sh',
  bat: 'batchfile',
  js: 'javascript',
  zs: 'javascript',
  md: 'markdown',
  html: 'html',
  xml: 'xml',
  css: 'css',
  log: 'log',
};

type Define = (
  id: string,
  dependencies: string[],
  factory: (require: (id: string) => any, exports: Record<string, unknown>) => void,
) => void;

let logReady = false;
function defineLogMode() {
  if (logReady) return;
  logReady = true;
  // Exists at runtime, but not in the published types.
  const { define } = ace as unknown as { define: Define };
  define(
    'ace/mode/log',
    ['require', 'exports', 'ace/lib/oop', 'ace/mode/text', 'ace/mode/text_highlight_rules'],
    (require, exports) => {
      const oop = require('ace/lib/oop');
      const { Mode: TextMode } = require('ace/mode/text');
      const { TextHighlightRules } = require('ace/mode/text_highlight_rules');
      function Rules(this: { $rules: unknown; normalizeRules(): void }) {
        this.$rules = {
          start: [
            { token: 'log-error', regex: '^.*[/ ](?:ERROR|FATAL|SEVERE)\\].*$' },
            { token: 'log-warn', regex: '^.*[/ ]WARN(?:ING)?\\].*$' },
            { token: 'log-error', regex: '^(?:Caused by:|[\\w$.]+(?:Exception|Error)\\b).*$' },
            { token: 'comment', regex: '^\\s+at .*$|^\\s*\\.\\.\\. \\d+ .*$' },
            { token: 'comment', regex: '^\\[[^\\]]*\\](?: \\[[^\\]]*\\])*:?' },
          ],
        };
        this.normalizeRules();
      }
      oop.inherits(Rules, TextHighlightRules);
      function Mode(this: { HighlightRules: unknown }) {
        this.HighlightRules = Rules;
      }
      oop.inherits(Mode, TextMode);
      exports.Mode = Mode;
    },
  );
}

export async function createEditor(element: HTMLElement, path: string, text: string): Promise<Ace.Editor> {
  const name = BY_EXTENSION[path.split('.').pop()?.toLowerCase() ?? ''] ?? 'text';
  await modes[name]?.();
  const editor = ace.edit(element, {
    value: text,
    useWorker: false,
    showPrintMargin: false,
    fontSize: 13,
    tabSize: 2,
    useSoftTabs: true,
    scrollPastEnd: 0.2,
    // Tab writes inside and Escape gives the keyboard back to the page.
    enableKeyboardAccessibility: true,
  });
  editor.session.setMode(`ace/mode/${name === 'json' ? 'json5' : name}`);
  // Its default theme paints its own colours: ours are the app's variables.
  editor.container.classList.remove('ace-tm');
  editor.container.classList.add('ace-fogat');
  editor.session.getUndoManager().reset();
  return editor;
}
