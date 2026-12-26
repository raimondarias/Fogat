import ace from 'ace-builds';
import type { Ace } from 'ace-builds';

import 'ace-builds/css/ace.css';
import './editor-theme.css';

// The packaged app only accepts styles from files: the ones Ace adds by itself
// are blocked there, and without them the editor is empty and endless.
ace.config.set('useStrictCSP', true);

// Adapted from Orbiont's ace-loader.ts: each language loads only when needed
// and without background workers, which the app's security policy blocks.
const modes: Record<string, () => Promise<unknown>> = {
  text: () => import('ace-builds/src-noconflict/mode-text'),
  json: () => import('ace-builds/src-noconflict/mode-json5'),
  toml: () => import('ace-builds/src-noconflict/mode-toml'),
  yaml: () => import('ace-builds/src-noconflict/mode-yaml'),
  properties: async () => definePropertiesMode(),
  ini: () => import('ace-builds/src-noconflict/mode-ini'),
  sh: () => import('ace-builds/src-noconflict/mode-sh'),
  batchfile: () => import('ace-builds/src-noconflict/mode-batchfile'),
  javascript: () => import('ace-builds/src-noconflict/mode-javascript'),
  markdown: () => import('ace-builds/src-noconflict/mode-markdown'),
  html: () => import('ace-builds/src-noconflict/mode-html'),
  xml: () => import('ace-builds/src-noconflict/mode-xml'),
  css: () => import('ace-builds/src-noconflict/mode-css'),
  java: () => import('ace-builds/src-noconflict/mode-java'),
  kotlin: () => import('ace-builds/src-noconflict/mode-kotlin'),
  groovy: () => import('ace-builds/src-noconflict/mode-groovy'),
  python: () => import('ace-builds/src-noconflict/mode-python'),
  typescript: () => import('ace-builds/src-noconflict/mode-typescript'),
  lua: () => import('ace-builds/src-noconflict/mode-lua'),
  php: () => import('ace-builds/src-noconflict/mode-php'),
  sql: () => import('ace-builds/src-noconflict/mode-sql'),
  powershell: () => import('ace-builds/src-noconflict/mode-powershell'),
  dockerfile: () => import('ace-builds/src-noconflict/mode-dockerfile'),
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
  snbt: 'json',
  env: 'properties',
  command: 'sh',
  mjs: 'javascript',
  java: 'java',
  kt: 'kotlin',
  kts: 'kotlin',
  groovy: 'groovy',
  gradle: 'groovy',
  py: 'python',
  ts: 'typescript',
  lua: 'lua',
  php: 'php',
  sql: 'sql',
  ps1: 'powershell',
  dockerfile: 'dockerfile',
};

type Define = (
  id: string,
  dependencies: string[],
  factory: (require: (id: string) => any, exports: Record<string, unknown>) => void,
) => void;

type Rule = { token: string | string[]; regex: string; next?: string };
const ready = new Set<string>();
/** A language of our own, from the pieces that a line can have. */
function defineMode(name: string, rules: Record<string, Rule[]>) {
  if (ready.has(name)) return;
  ready.add(name);
  // Exists at runtime, but not in the published types.
  const { define } = ace as unknown as { define: Define };
  define(
    `ace/mode/${name}`,
    ['require', 'exports', 'ace/lib/oop', 'ace/mode/text', 'ace/mode/text_highlight_rules'],
    (require, exports) => {
      const oop = require('ace/lib/oop');
      const { Mode: TextMode } = require('ace/mode/text');
      const { TextHighlightRules } = require('ace/mode/text_highlight_rules');
      function Rules(this: { $rules: unknown; normalizeRules(): void }) {
        this.$rules = rules;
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

const defineLogMode = () =>
  defineMode('log', {
    start: [
      { token: 'log-error', regex: '^.*[/ ](?:ERROR|FATAL|SEVERE)\\].*$' },
      { token: 'log-warn', regex: '^.*[/ ]WARN(?:ING)?\\].*$' },
      { token: 'log-error', regex: '^(?:Caused by:|[\\w$.]+(?:Exception|Error)\\b).*$' },
      { token: 'comment', regex: '^\\s+at .*$|^\\s*\\.\\.\\. \\d+ .*$' },
      { token: 'comment', regex: '^\\[[^\\]]*\\](?: \\[[^\\]]*\\])*:?' },
    ],
  });

/** Ace's own paints every value the same; here switches and numbers stand out. */
const definePropertiesMode = () =>
  defineMode('properties', {
    start: [
      { token: 'comment', regex: '^\\s*[#!].*$' },
      { token: ['variable', 'keyword.operator'], regex: '^(\\s*(?:\\\\.|[^=:\\s\\\\])+)(\\s*[=:]\\s*)', next: 'value' },
      { token: 'variable', regex: '^\\s*\\S+$' },
    ],
    value: [
      { token: 'constant.language', regex: '(?:true|false|null)\\s*$', next: 'start' },
      { token: 'constant.numeric', regex: '[+-]?\\d+(?:\\.\\d+)?\\s*$', next: 'start' },
      { token: 'constant.language.escape', regex: '\\\\u[0-9a-fA-F]{4}[0-9a-fk-orA-FK-OR]?|\\\\.|\\u00a7.|&[0-9a-fk-or]' },
      { token: 'string', regex: '.$', next: 'start' },
      { token: 'string', regex: '$|^', next: 'start' },
      { token: 'string', regex: '[^\\\\\\u00a7&]' },
      { token: 'string', regex: '.' },
    ],
  });

export async function createEditor(element: HTMLElement, path: string, text: string): Promise<Ace.Editor> {
  const name = BY_EXTENSION[path.split(/[./\\]/).pop()?.toLowerCase() ?? ''] ?? 'text';
  await modes[name]?.();
  const editor = ace.edit(element, {
    value: text,
    useWorker: false,
    showPrintMargin: false,
    // Monaco's measures, with the app's own monospaced font.
    fontSize: 14,
    fontFamily: 'ui-monospace, SFMono-Regular, Menlo, Consolas, "Liberation Mono", monospace',
    cursorStyle: 'slim',
    highlightIndentGuides: true,
    tabSize: 2,
    useSoftTabs: true,
    scrollPastEnd: 0.2,
    // Tab writes inside and Escape gives the keyboard back to the page.
    enableKeyboardAccessibility: true,
  });
  editor.session.setMode(`ace/mode/${name === 'json' ? 'json5' : name}`);
  // Its default theme paints its own colours: ours are the app's variables.
  editor.container.classList.remove('ace-tm');
  editor.container.classList.add('ace-fogat', `ace-lang-${name}`);
  editor.session.getUndoManager().reset();
  return editor;
}
