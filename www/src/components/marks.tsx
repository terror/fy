import { useState } from 'react';

import { type Token, tokenize } from '../lib/tokenize';
import source from '../scripts/marks.fy?raw';
import { Panel } from './panel';
import { Section } from './section';

const MARKS = [
  { mark: '( )', matches: /^[()]$/, text: 'calls a function' },
  { mark: '[ ]', matches: /^[[\]]$/, text: 'makes a list, or takes one apart' },
  { mark: '{ }', matches: /^[{}]$/, text: 'makes a map, or takes one apart' },
  { mark: 'name:', matches: /:$/, text: 'names the value after it' },
  { mark: '.', matches: /^\.\w/, text: 'reads a field' },
  { mark: '&', matches: /^&$/, text: 'stands for the rest' },
  { mark: '=>', matches: /^=>$/, text: 'leads to a result' },
];

const TOKENS = tokenize(source.trimEnd());

const lit = ({ kind, text }: Token, matches: RegExp) =>
  kind !== 'hole' && kind !== 'string' && matches.test(text);

export function Marks() {
  const [current, setCurrent] = useState(0);

  return (
    <Section
      title='A small, consistent syntax'
      text='There are seven marks, and each has one meaning. The label that names an argument also names a map key, a struct field and a pattern.'
    >
      <div className='grid grid-cols-[minmax(0,1fr)] items-start gap-6 md:grid-cols-[minmax(0,370px)_minmax(0,1fr)] lg:gap-10'>
        <ul className='-mx-3 max-md:order-last md:mr-0'>
          {MARKS.map((item, index) => (
            <li key={item.mark}>
              <button
                type='button'
                aria-pressed={index === current}
                onClick={() => setCurrent(index)}
                onFocus={() => setCurrent(index)}
                onPointerEnter={() => setCurrent(index)}
                className='group text-haze aria-pressed:text-cream aria-pressed:bg-raised flex min-h-11 w-full cursor-pointer items-baseline gap-4 rounded-[8px] px-3 py-2 text-left text-[17px]'
              >
                <span className='mono group-aria-pressed:text-glow w-[4.5ch] shrink-0 text-[20px] font-bold'>
                  {item.mark}
                </span>
                {item.text}
              </button>
            </li>
          ))}
        </ul>
        <Panel title='orders.fy'>
          <pre className='code p-5'>
            <code>
              {TOKENS.map((token, index) => (
                <span
                  key={index}
                  className={
                    lit(token, MARKS[current].matches)
                      ? 'text-glow font-bold'
                      : 'text-dim'
                  }
                >
                  {token.text}
                </span>
              ))}
            </code>
          </pre>
        </Panel>
      </div>
    </Section>
  );
}
