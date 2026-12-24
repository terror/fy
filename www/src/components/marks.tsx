import { useState } from 'react';

import { type Token, tokenize } from '../lib/tokenize';
import source from '../scripts/marks.fy?raw';
import { Section } from './section';

const MARKS = [
  { mark: '( )', matches: /^[()]$/, text: 'does something' },
  { mark: '[ ]', matches: /^[[\]]$/, text: 'makes a list, or takes one apart' },
  { mark: '{ }', matches: /^[{}]$/, text: 'makes a map, or takes one apart' },
  { mark: 'name:', matches: /:$/, text: 'names what comes next' },
  { mark: '.', matches: /^\.\w/, text: 'reaches inside' },
  { mark: '&', matches: /^&$/, text: 'is the rest of them' },
  { mark: '=>', matches: /^=>$/, text: 'leads to a result' },
];

const TOKENS = tokenize(source.trimEnd());

const lit = ({ kind, text }: Token, matches: RegExp) =>
  kind !== 'string' && matches.test(text);

export function Marks() {
  const [current, setCurrent] = useState(MARKS[0]);

  return (
    <Section
      title='Seven marks. One meaning each.'
      text='The label that names an argument also names a map key, a struct field and a pattern. Learn a mark once and you can read it everywhere.'
    >
      <div className='grid grid-cols-[minmax(0,1fr)] items-start gap-10 lg:grid-cols-[320px_minmax(0,1fr)] lg:gap-16'>
        <ul>
          {MARKS.map((item) => (
            <li key={item.mark}>
              <button
                type='button'
                aria-pressed={item === current}
                onClick={() => setCurrent(item)}
                onFocus={() => setCurrent(item)}
                onPointerEnter={() => setCurrent(item)}
                className='group text-haze aria-pressed:text-cream flex min-h-12 w-full cursor-pointer items-baseline gap-4 py-2 text-left text-[17px]'
              >
                <span className='mono group-aria-pressed:text-glow w-[4.5ch] shrink-0 text-[20px] font-bold'>
                  {item.mark}
                </span>
                {item.text}
              </button>
            </li>
          ))}
        </ul>
        <pre className='code'>
          <code>
            {TOKENS.map((token, index) => (
              <span
                key={index}
                className={
                  lit(token, current.matches)
                    ? 'bg-glow text-plum rounded-[5px] font-bold'
                    : 'text-haze'
                }
              >
                {token.text}
              </span>
            ))}
          </code>
        </pre>
      </div>
    </Section>
  );
}
