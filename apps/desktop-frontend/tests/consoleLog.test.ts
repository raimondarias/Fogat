import assert from 'node:assert/strict';
import { test } from 'node:test';

import { cut, highlight, plain, readable, readSpans } from '../src/ansi.ts';
import { append, filterOf, findProblems, piecesOf, type Entry } from '../src/consoleLog.ts';

const read = (...texts: string[]): Entry[] =>
  append([], texts.map((text, seq) => ({ seq, run: 1, text })));
const problems = (...texts: string[]) => findProblems(read(...texts)).map((p) => [p.id, p.subject]);

test('reads the format of every server type', () => {
  const [paper, fabric, neoforge, mod] = read(
    '[12:00:01 WARN]: [Essentials] Old version',
    '[16:18:27] [main/INFO]: (FabricLoader) Loading 90 mods',
    '[24Dec2026 16:18:27.123] [main/ERROR] [net.neoforged.fml/CORE]: Boom',
    '[16:18:27] [main/WARN]: [MELODY] Disabling Melody',
  );
  assert.deepEqual([paper?.level, paper?.source, paper?.message], ['warn', 'Essentials', '[Essentials] Old version']);
  assert.deepEqual([fabric?.level, fabric?.source, fabric?.time], ['info', 'FabricLoader', '16:18:27']);
  assert.deepEqual([neoforge?.level, neoforge?.message], ['error', '[net.neoforged.fml/CORE]: Boom']);
  assert.equal(mod?.source, 'MELODY');
});

test('keeps a stack trace under its error', () => {
  const entries = read(
    '[16:18:28] [main/ERROR]: Failed to load properties from file: server.properties',
    'java.nio.file.NoSuchFileException: server.properties',
    '\tat java.base/sun.nio.fs.UnixException.translateToIOException(UnixException.java:92) ~[?:?]',
    '[16:18:28] [main/WARN]: Failed to load eula.txt',
  );
  assert.equal(entries.length, 2);
  assert.equal(entries[0]?.details.length, 2);
  assert.deepEqual(findProblems(entries), []);
});

test('tells players from the rest', () => {
  const entries = read(
    '[12:00:00 INFO]: Alex joined the game',
    '[12:00:00 INFO]: <Alex> hola [a] todos',
    '[12:00:00 INFO]: [Not Secure] [Server] hey',
    '[12:00:00 INFO]: Alex left the game',
    '[12:00:00 INFO]: Done (12.345s)! For help, type "help"',
  );
  assert.deepEqual(entries.map((e) => e.kind), ['join', 'chat', 'chat', 'leave', 'ready']);
  assert.deepEqual(entries.map(filterOf), ['players', 'players', 'players', 'players', 'info']);
  assert.deepEqual([entries[1]?.source, entries[1]?.message], ['Alex', '<Alex> hola [a] todos']);
});

test('explains the known problems and who causes them', () => {
  assert.deepEqual(problems('[12:00:00 WARN]: **** FAILED TO BIND TO PORT!'), [['port', '']]);
  assert.deepEqual(
    problems(
      "[12:00:00 ERROR]: Could not load 'plugins/Foo.jar' in folder 'plugins'",
      'org.bukkit.plugin.UnknownDependencyException: Unknown/missing dependency plugins: [Vault]. Please download and install these plugins to run Foo.',
    ),
    [['missingMod', 'Vault']],
  );
  assert.deepEqual(problems('[12:00:00 ERROR]: Error occurred while enabling Foo v1.0 (Is it up to date?)'), [
    ['pluginFailed', 'Foo'],
  ]);
  assert.deepEqual(
    problems(
      'Error: LinkageError occurred while loading main class net.minecraft.bundler.Main',
      'java.lang.UnsupportedClassVersionError: net/minecraft/bundler/Main has been compiled by a more recent version of the Java Runtime',
    ),
    [['java', '']],
  );
  assert.deepEqual(problems("[12:00:00 WARN]: Can't keep up! Is the server overloaded? Running 5000ms behind"), [
    ['overloaded', ''],
  ]);
});

test('says which Java a plugin needs', () => {
  const [found] = findProblems(
    read(
      "[15:54:11] [Server thread/ERROR]: [ModernPluginLoadingStrategy] Could not load plugin 'worldedit.jar' in folder 'plugins'",
      'org.bukkit.plugin.InvalidPluginException: java.lang.UnsupportedClassVersionError: com/x/Plugin has been compiled by a more recent version of the Java Runtime (class file version 69.0), this version only recognizes up to 65.0',
    ),
  );
  assert.deepEqual([found?.id, found?.subject, found?.java], ['pluginJava', 'worldedit.jar', 25]);
});

test('counts repeats, puts errors first and ignores what players write', () => {
  const found = findProblems(
    read(
      '[12:00:00 ERROR]: java.lang.OutOfMemoryError: Java heap space',
      "[12:00:01 WARN]: Can't keep up! Is the server overloaded?",
      "[12:00:02 WARN]: Can't keep up! Is the server overloaded?",
      '[12:00:03 INFO]: <Alex> FAILED TO BIND TO PORT',
      '[12:00:04 ERROR]: This crash report has been saved to: /x/crash-reports/crash-1.txt',
    ),
  );
  assert.deepEqual(found.map((p) => [p.id, p.count]), [
    ['memory', 1],
    ['overloaded', 2],
  ]);
});

test('Paper 26 marks what the game itself says', () => {
  const [joined, saved] = append([], [
    { seq: 0, run: 0, text: '[12:00:00 INFO]: System chat: Alex joined the game' },
    { seq: 1, run: 0, text: '[12:00:01 INFO]: System chat: Saved the game' },
  ]);
  assert.equal(joined?.kind, 'join');
  assert.equal(saved?.message, 'System chat: Saved the game');
});

test('reads the official Bedrock server', () => {
  const at = '[2026-12-25 07:37:41:454';
  const [first, joined, left, ready, port] = append(
    [],
    [
      'NO LOG FILE! - [2026-12-25 07:37:40:100 WARN] careful',
      `${at} INFO] Player connected: Mi Nombre, xuid: 253`,
      `${at} INFO] Player disconnected: Mi Nombre, xuid: 253, pfid: 1`,
      `${at} INFO] Server started.`,
      `${at} ERROR] Port [19132] may be in use by another process. Free up port or adjust via the server.properties file.`,
    ].map((text, seq) => ({ seq, run: 1, text })),
  );
  assert.deepEqual([first?.level, first?.time, first?.message], ['warn', '07:37:40', 'careful']);
  assert.deepEqual([joined?.kind, left?.kind, ready?.kind], ['join', 'leave', 'ready']);
  assert.equal(findProblems([port as Entry])[0]?.id, 'port');
});

test('understands Fabric in any language', () => {
  const [missing] = findProblems(
    read(
      '[12:35:55] [main/INFO]: Reason: [HARD_DEP entityculling 1.12.3 {depends fabric-api @ [*]}]',
      '[12:35:55] [main/INFO]: Fix: add [add:fabric-api 1 ([(-∞,∞)])], remove [], replace []',
      '[12:35:55] [main/ERROR]: Incompatible mods found!',
      'net.fabricmc.loader.impl.FormattedException: Some of your mods are incompatible with the game or each other!',
      'Hemos encontrado una solución prometedora:',
      '\t - Instala fabric-api, cualquier versión.',
    ),
  );
  assert.deepEqual([missing?.id, missing?.subject], ['missingMod', 'fabric-api']);
  const [other, ...rest] = findProblems(
    read(
      '[12:36:17] [main/INFO]: Reason: [HARD_DEP lithium 0.11.4 {depends minecraft @ [1.20.1]}]',
      '[12:36:17] [main/INFO]: Fix: add [], remove [], replace [[minecraft 1.21.1] -> add:minecraft 1.20.1 ([[1.20.1,1.20.1]])]',
      '[12:36:17] [main/ERROR]: Incompatible mods found!',
    ),
  );
  assert.equal(other?.id, 'modConflict');
  assert.match(other?.text ?? '', /HARD_DEP lithium/);
  assert.equal(rest.length, 0);
});

test('tells a mod for the game from a broken one', () => {
  assert.deepEqual(
    problems(
      "[12:00:00] [main/ERROR]: Failed to start the minecraft server",
      "java.lang.RuntimeException: Could not execute entrypoint stage 'main' due to errors, provided by 'somemod' at 'x.Main'!",
      'Caused by: java.lang.RuntimeException: Cannot load class net.minecraft.class_310 in environment type SERVER',
    ),
    [['clientMod', 'somemod']],
  );
  assert.deepEqual(problems('Unrecognized VM option \'UseZGCC\''), [['javaOptions', '']]);
});

const E = '\u001b';

test('keeps the colours of the server and the whole message', () => {
  const text = '[12:00:00 INFO]: [My Plugin] v1.0 ready';
  const [entry] = append([], [
    { seq: 0, run: 1, text, styled: `[12:00:00 INFO]: ${E}[38;2;255;0;128m[My Plugin]${E}[0m v1.0 ${E}[32;1mready` },
  ]);
  assert.deepEqual([entry?.raw, entry?.message, entry?.source], [text, '[My Plugin] v1.0 ready', 'My Plugin']);
  assert.equal(entry?.styled, true);
  assert.deepEqual(entry?.spans.map((s) => [s.text, !!s.colour, !!s.bold]), [
    ['[My Plugin]', true, false],
    [' v1.0 ', false, false],
    ['ready', true, true],
  ]);
  assert.deepEqual(entry?.spans[0]?.colour, [255, 0, 128]);
});

test('tells who speaks when the server gives no colours', () => {
  const [entry] = read('[12:00:00 INFO]: [Vault] hello');
  assert.deepEqual(piecesOf(entry as Entry).map((p) => [p.text, 'source' in p]), [
    ['[', false],
    ['Vault', true],
    ['] hello', false],
  ]);
});

test('understands the codes of Minecraft', () => {
  const spans = readSpans('§aGreen §lbold§r plain §x§f§f§8§0§0§0hex');
  assert.equal(plain(spans), 'Green bold plain hex');
  assert.deepEqual(spans.map((s) => s.colour), [[85, 255, 85], [85, 255, 85], undefined, [255, 128, 0]]);
  assert.equal(spans[1]?.bold, true);
});

test('never fails nor hides text with broken codes', () => {
  for (const code of ['38', '38;5', '38;5;999', '38;2;1', '38;2;999;0;0', ';;;', '1;38;2;1;2;3;4', '77']) {
    assert.equal(plain(readSpans(`a${E}[${code}mb`)), 'ab', code);
  }
  assert.equal(plain(readSpans('100 § and §z')), '100 § and §z');
});

test('art made of lines is not folded away', () => {
  const entries = read('[12:00:00 INFO]: Loading', '  | _  \\ ', '  \\ \\/ / ');
  assert.equal(entries.length, 3);
});

test('finds text across colours', () => {
  const found = highlight(readSpans(`one ${E}[31mt${E}[32mwo three`), 'two');
  assert.equal(plain(found), 'one two three');
  assert.equal(plain(found.filter((s) => s.hit)), 'two');
  assert.equal(plain(cut(readSpans('abcdef'), 2, 4)), 'cd');
});

test('every colour can be read on both themes', () => {
  assert.deepEqual(readable([255, 255, 255], [15, 17, 20]), [255, 255, 255]);
  assert.notDeepEqual(readable([0, 0, 170], [15, 17, 20]), [0, 0, 170]);
  assert.notDeepEqual(readable([255, 255, 85], [255, 255, 255]), [255, 255, 85]);
});
