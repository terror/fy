import { beforeAll, expect, test } from 'bun:test';
import { createRequire } from 'node:module';
import { OnigScanner, OnigString, loadWASM } from 'vscode-oniguruma';
import { type IGrammar, INITIAL, Registry } from 'vscode-textmate';

import source from '../syntaxes/fy.tmLanguage.json';

let grammar: IGrammar;

beforeAll(async () => {
  const wasm = createRequire(import.meta.url).resolve(
    'vscode-oniguruma/release/onig.wasm'
  );

  await loadWASM(await Bun.file(wasm).arrayBuffer());

  const registry = new Registry({
    loadGrammar: async () => source as never,
    onigLib: Promise.resolve({
      createOnigScanner: (patterns) => new OnigScanner(patterns),
      createOnigString: (string) => new OnigString(string),
    }),
  });

  grammar = (await registry.loadGrammar('source.fy'))!;
});

const scopes = (text: string) => {
  let state = INITIAL;

  return text.split('\n').flatMap((line) => {
    const { ruleStack, tokens } = grammar.tokenizeLine(line, state);

    state = ruleStack;

    return tokens
      .map(({ endIndex, scopes, startIndex }) => [
        line.slice(startIndex, endIndex),
        scopes.at(-1)!.replace(/\.fy$/, ''),
      ])
      .filter(
        ([text, scope]) =>
          /[^\s"#r]|^r$/.test(text) && !scope.startsWith('punctuation')
      );
  });
};

test('definitions', () => {
  expect(
    scopes('(define (foo! bar baz: -1.5) (bob bar .qux Foo)) ; a')
  ).toEqual([
    ['define', 'keyword.control'],
    ['foo!', 'entity.name.function'],
    ['bar', 'variable.other'],
    ['baz:', 'variable.parameter'],
    ['-1.5', 'constant.numeric'],
    ['bob', 'entity.name.function'],
    ['bar', 'variable.other'],
    ['.qux', 'variable.other.property'],
    ['Foo', 'entity.name.type'],
    ['; a', 'comment.line.semicolon'],
  ]);
});

test('bindings are not calls', () => {
  expect(scopes('(fn (foo) (let bar (baz 1) (-> foo)))')).toEqual([
    ['fn', 'keyword.control'],
    ['foo', 'variable.other'],
    ['let', 'keyword.control'],
    ['bar', 'entity.name.function'],
    ['baz', 'variable.other'],
    ['1', 'constant.numeric'],
    ['->', 'keyword.control'],
    ['foo', 'variable.other'],
  ]);
});

test('names that look like something else', () => {
  expect(scopes('(define-foo let-bar x-1 true? 0xfF -)')).toEqual([
    ['define-foo', 'entity.name.function'],
    ['let-bar', 'variable.other'],
    ['x-1', 'variable.other'],
    ['true?', 'variable.other'],
    ['0xfF', 'constant.numeric'],
    ['-', 'variable.other'],
  ]);
});

test('strings', () => {
  expect(scopes('"foo\\n{(get {bar: "baz"} qux)}" r"{a}"')).toEqual([
    ['foo', 'string.quoted.double'],
    ['\\n', 'constant.character.escape'],
    ['get', 'entity.name.function'],
    ['bar:', 'variable.parameter'],
    ['baz', 'string.quoted.double'],
    ['qux', 'variable.other'],
    ['{a}', 'string.quoted.raw'],
  ]);
  expect(scopes('"""\nfoo {bar}\n""" nil')).toEqual([
    ['foo ', 'string.quoted.triple'],
    ['bar', 'variable.other'],
    ['nil', 'constant.language'],
  ]);
});
