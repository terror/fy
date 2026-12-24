export type Token = { kind?: string; text: string };

const KEYWORDS = new Set([
  '->',
  'and',
  'begin',
  'catch',
  'cond',
  'define',
  'define-once',
  'else',
  'export',
  'finally',
  'fn',
  'for',
  'if',
  'import',
  'let',
  'macro',
  'match',
  'or',
  'quote',
  'set!',
  'struct',
  'try',
  'unless',
  'update!',
  'when',
  'while',
  'with',
]);

const NAME = '[A-Za-z_*/?!<>=+-][\\w*/?!<>=+-]*';

const FY = new RegExp(
  [
    '(?<comment>;[^\\n]*)',
    '(?<string>r#"[^]*?(?:"#|$)|r"[^"]*(?:"|$)|"""[^]*?(?:"""|$)|"(?:\\\\[^]|\\{(?:"[^"\\n]*"|[^"}\\n])*\\}|[^"\\\\])*(?:"|$))',
    `(?<label>${NAME}:(?=[\\s)\\]}]|$))`,
    '(?<number>-?\\d[\\w.]*|[+-]inf|\\+nan)',
    '(?<mark>=>|&|\\.\\.\\.)',
    '(?<bracket>[()\\[\\]{}])',
    `(?<accessor>\\.${NAME})`,
    `(?<name>${NAME})`,
    '(?<rest>\\s+|[^])',
  ].join('|'),
  'g'
);

const RUST =
  /(?<comment>\/\/[^\n]*)|(?<string>r?"(?:\\[^]|[^"\\])*"|r#"[^]*?"#)|(?<keyword>\b(?:let|mut|fn|use|struct|impl|for|in|if|else|match|pub|move|return|self|Self)\b)|(?<type>\b[A-Z]\w*)|(?<number>\b\d[\w.]*)|(?<bracket>[()[\]{}])|(?<rest>\w+|\s+|[^])/g;

const name = (text: string) => {
  if (KEYWORDS.has(text)) return 'keyword';
  if (/^(true|false|nil)$/.test(text)) return 'constant';
  if (/^[A-Z]/.test(text)) return 'type';

  return undefined;
};

export function tokenize(source: string, language = 'fy'): Token[] {
  if (language !== 'fy' && language !== 'rust') return [{ text: source }];

  return [...source.matchAll(language === 'fy' ? FY : RUST)].map((match) => {
    const [kind] = Object.entries(match.groups!).find(([, text]) => text)!;
    const [text] = match;

    if (kind === 'rest') return { text };

    return { kind: kind === 'name' ? name(text) : kind, text };
  });
}
