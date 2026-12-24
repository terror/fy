import { expect, test } from 'bun:test';

import { decode, encode } from './share';

test('round trip', async () => {
  const source = '(print "λ foo")\n'.repeat(100);
  const hash = await encode(source);

  expect(hash).toMatch(/^[\w-]+$/);
  expect(await decode(hash)).toBe(source);
});
