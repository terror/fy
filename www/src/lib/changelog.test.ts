import { expect, test } from 'bun:test';

import { releases } from './changelog';

test('release names keep their links', () => {
  expect(releases('## [foo](bar) - baz\n\n### Bob\n\n- `qux`')).toEqual([
    {
      groups: [{ items: ['<code>qux</code>'], name: 'Bob' }],
      name: '<a href="bar">foo</a> - baz',
    },
  ]);
});
