const NAME = '[A-Za-z_*/?!<>=+-][\\w*/?!<>=+-]*';

const pattern = (kinds: Record<string, string>) =>
  new RegExp(
    [...Object.entries(kinds), ['rest', '\\s+|\\w+|[^]']]
      .map(([kind, source]) => `(?<${kind}>${source})`)
      .join('|'),
    'g'
  );

const FY = pattern({
  comment: ';[^\\n]*|#;',
  string:
    'r#"[^]*?(?:"#|$)|r"[^"]*(?:"|$)|"""[^]*?(?:"""|$)|"(?:\\\\[^]|\\{(?:"[^"\\n]*"|[^"}\\n])*\\}|[^"\\\\])*(?:"|$)',
  label: `${NAME}:(?=[\\s)\\]}]|$)`,
  number: '-?\\d[\\w.]*|[+-]inf|\\+nan',
  mark: '=>|&|\\.\\.\\.',
  bracket: '[()\\[\\]{}]',
  accessor: `\\.${NAME}`,
  name: NAME,
});

const LUA = pattern({
  comment: '--[^\\n]*',
  string: `"[^"\\n]*"|'[^'\\n]*'`,
  keyword:
    '\\b(?:and|do|else|elseif|end|for|function|if|in|local|not|or|return|then|while)\\b',
  constant: '\\b(?:false|nil|true)\\b',
  number: '\\b\\d[\\w.]*',
  function: '\\b\\w+(?=\\()',
  bracket: '[()[\\]{}]',
});

const RUST = pattern({
  comment: '//[^\\n]*',
  string: 'r#"[^]*?"#|r?"(?:\\\\[^]|[^"\\\\])*"',
  attribute: '#!?\\[[^\\]\\n]*\\]',
  keyword:
    '\\b(?:Self|as|break|const|else|enum|fn|for|if|impl|in|let|loop|match|mod|move|mut|pub|ref|return|self|static|struct|trait|type|use|where|while)\\b',
  constant: '\\b(?:false|true)\\b',
  type: '\\b[A-Z]\\w*',
  number: '\\b\\d[\\w.]*',
  function: '\\b\\w+!(?=[(\\[{ ])|\\b\\w+(?=\\(|::<)',
  mark: '=>|->',
  bracket: '[()[\\]{}]',
});

const SHELL = pattern({
  comment: '(?<=^|\\s)#[^\\n]*',
  string: `"[^"\\n]*"|'[^'\\n]*'`,
  prompt: '(?<=^|\\n)\\$(?= )',
  function: '(?<=(?:^|\\n|&& |\\| )(?:\\$ )?)[\\w./-]+',
  label: '(?<= )--?\\w[\\w-]*',
  mark: '&&|[|<>\\\\]',
  word: '[\\w./:@-]+',
});

export const LANGUAGES: Record<string, RegExp> = {
  bash: SHELL,
  console: SHELL,
  fy: FY,
  lua: LUA,
  rust: RUST,
  sh: SHELL,
};

export const KEYWORDS = new Set([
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
