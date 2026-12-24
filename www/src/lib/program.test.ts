import { expect, test } from 'bun:test';

import { pack, unpack } from './program';
import { encode } from './share';

test('round trip', async () => {
  const program = { input: 'foo\n', source: '(read-line)' };

  expect(await unpack(await pack(program))).toEqual(program);
});

test('input is optional', async () => {
  expect(await unpack(await encode('foo'))).toEqual({
    input: '',
    source: 'foo',
  });
});
