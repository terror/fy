import { KEYWORDS, LANGUAGES } from './languages';

export type Token = { kind?: string; text: string };

const BINDERS = new Set(['fn', 'for', 'let']);

const isBlank = ({ text }: Token) => /^\s*$/.test(text);

function name(text: string, before: Token[]) {
  if (KEYWORDS.has(text)) return 'keyword';
  if (/^(true|false|nil)$/.test(text)) return 'constant';
  if (/^[A-Z]/.test(text)) return 'type';

  const [open, head, outer] = before;

  if (open?.text !== '(') return undefined;

  const binds =
    head?.kind === 'keyword' ? head : head?.kind ? undefined : outer;

  return binds && BINDERS.has(binds.text) ? undefined : 'function';
}

function string(text: string): Token[] {
  if (text.startsWith('r')) return [{ kind: 'string', text }];

  const tokens: Token[] = [];

  let start = 0;

  for (let i = 0; i < text.length; i++) {
    if (text[i] === '\\') {
      i++;
      continue;
    }

    if (text[i] !== '{') continue;

    let depth = 0;
    let end = i;

    do {
      if (text[end] === '{') depth++;
      if (text[end] === '}') depth--;
      end++;
    } while (depth > 0 && end < text.length);

    if (depth > 0) break;

    tokens.push(
      { kind: 'string', text: text.slice(start, i) },
      { kind: 'hole', text: '{' },
      ...tokenize(text.slice(i + 1, end - 1)),
      { kind: 'hole', text: '}' }
    );

    start = end;
    i = end - 1;
  }

  tokens.push({ kind: 'string', text: text.slice(start) });

  return tokens.filter(({ text }) => text);
}

export function tokenize(source: string, language = 'fy'): Token[] {
  const pattern = LANGUAGES[language];

  if (!pattern) return [{ text: source }];

  const tokens: Token[] = [];

  let before: Token[] = [];

  for (const match of source.matchAll(pattern)) {
    const [text] = match;

    const [kind] = Object.entries(match.groups!).find(([, text]) => text)!;

    if (kind === 'string' && language === 'fy') {
      tokens.push(...string(text));
    } else if (kind === 'name') {
      tokens.push({ kind: name(text, before), text });
    } else if (kind === 'rest' || kind === 'word') {
      tokens.push({ text });
    } else {
      tokens.push({ kind, text });
    }

    const last = tokens[tokens.length - 1];

    if (!isBlank(last)) before = [last, ...before].slice(0, 3);
  }

  return tokens;
}
