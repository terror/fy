import { expect, test } from 'bun:test';

import { parse } from './docs';

test('details keep inline code', () => {
  const { pages } = parse({
    'README.md':
      '# foo\n\nbar\n\n## baz\n\n- [bob](bob.md): Get the `fy` command.\n',
    'bob.md': '# bob\n',
  });

  expect(pages.map(({ detail }) => detail)).toEqual(['Get the fy command.']);
});
