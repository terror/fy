import { expect, test } from 'bun:test';

import { tokenize } from './tokenize';

const kinds = (source: string) =>
  tokenize(source)
    .filter(({ kind }) => kind)
    .map(({ kind, text }) => [kind, text]);

test('tokens join back into the source', () => {
  const source = '(foo "a\\"b" x: 1 .bar) ; baz\n"""\n"""';

  expect(
    tokenize(source)
      .map(({ text }) => text)
      .join('')
  ).toBe(source);
});

test('kinds', () => {
  expect(kinds('(define x: -1 Foo .bar => "a" nil x-1)')).toEqual([
    ['bracket', '('],
    ['keyword', 'define'],
    ['label', 'x:'],
    ['number', '-1'],
    ['type', 'Foo'],
    ['accessor', '.bar'],
    ['mark', '=>'],
    ['string', '"a"'],
    ['constant', 'nil'],
    ['bracket', ')'],
  ]);
});

test('strings hold strings inside holes', () => {
  expect(kinds('"a {(join b " and ")}" c: "{"')).toEqual([
    ['string', '"a {(join b " and ")}"'],
    ['label', 'c:'],
    ['string', '"{"'],
  ]);
});
