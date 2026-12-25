import { expect, test } from 'bun:test';

import { tokenize } from './tokenize';

const kinds = (source: string, language?: string) =>
  tokenize(source, language)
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

test('code inside strings', () => {
  expect(kinds('"a {(join b " and ")}" r"{c}" d: "{"')).toEqual([
    ['string', '"a '],
    ['hole', '{'],
    ['bracket', '('],
    ['function', 'join'],
    ['string', '" and "'],
    ['bracket', ')'],
    ['hole', '}'],
    ['string', '"'],
    ['string', 'r"{c}"'],
    ['label', 'd:'],
    ['string', '"{"'],
  ]);
});

test('functions', () => {
  const functions = (source: string) =>
    kinds(source)
      .filter(([kind]) => kind === 'function')
      .map(([, text]) => text);

  expect(functions('(define (foo bar) (baz (bob) qux))')).toEqual([
    'foo',
    'baz',
    'bob',
  ]);
  expect(functions('(fn (foo) (for (bar baz) (let (bob 1) (qux))))')).toEqual([
    'qux',
  ]);
  expect(functions('(let foo (bar 1) (foo bar))')).toEqual(['foo']);
});

test('other languages', () => {
  const check = (language: string, source: string, expected: string[][]) =>
    expect(kinds(source, language)).toEqual(expected);

  check('sh', '$ foo --bar "baz" && bob # qux', [
    ['prompt', '$'],
    ['function', 'foo'],
    ['label', '--bar'],
    ['string', '"baz"'],
    ['mark', '&&'],
    ['function', 'bob'],
    ['comment', '# qux'],
  ]);
  check('lua', "local foo = bar('baz', true) -- bob", [
    ['keyword', 'local'],
    ['function', 'bar'],
    ['bracket', '('],
    ['string', "'baz'"],
    ['constant', 'true'],
    ['bracket', ')'],
    ['comment', '-- bob'],
  ]);
  check('rust', '#[foo] let bar = Baz::bob::<u8>(1); // qux', [
    ['attribute', '#[foo]'],
    ['keyword', 'let'],
    ['type', 'Baz'],
    ['function', 'bob'],
    ['bracket', '('],
    ['number', '1'],
    ['bracket', ')'],
    ['comment', '// qux'],
  ]);
});
