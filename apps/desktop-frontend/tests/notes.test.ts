import assert from 'node:assert/strict';
import { test } from 'node:test';

import { parseNotes, type Block } from '../src/notes.ts';

const plain = (text: string) => [{ type: 'text', text }];

test('reads release notes as headings, paragraphs and lists', () => {
  const blocks = parseNotes(
    [
      'The phone now does almost everything the PC does.',
      '',
      '**From the phone**',
      '- Create servers and follow their installation',
      '- Browse and edit',
      '  configuration files',
      '',
      '## On the PC',
      '* New installers on macOS and Windows',
      '',
      'This is still a beta.',
      'Keep copies of your worlds.',
    ].join('\r\n'),
  );
  assert.deepEqual(blocks, [
    { type: 'paragraph', content: plain('The phone now does almost everything the PC does.') },
    { type: 'heading', content: plain('From the phone') },
    {
      type: 'list',
      items: [plain('Create servers and follow their installation'), plain('Browse and edit configuration files')],
    },
    { type: 'heading', content: plain('On the PC') },
    { type: 'list', items: [plain('New installers on macOS and Windows')] },
    { type: 'paragraph', content: plain('This is still a beta. Keep copies of your worlds.') },
  ] satisfies Block[]);
});

test('reads bold, code and https links inside a line', () => {
  assert.deepEqual(parseNotes('**New:** run `/list`, see [the site](https://xero.lol).'), [
    {
      type: 'paragraph',
      content: [
        { type: 'bold', text: 'New:' },
        { type: 'text', text: ' run ' },
        { type: 'code', text: '/list' },
        { type: 'text', text: ', see ' },
        { type: 'link', text: 'the site', url: 'https://xero.lol' },
        { type: 'text', text: '.' },
      ],
    },
  ]);
});

test('leaves HTML and other addresses as text', () => {
  for (const line of [
    '<img src=x onerror=alert(1)>',
    '[click](javascript:alert(1))',
    '[click](http://example.com)',
    'an unfinished **bold',
  ]) {
    assert.deepEqual(parseNotes(line), [{ type: 'paragraph', content: plain(line) }]);
  }
});
