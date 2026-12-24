import { run } from 'fy-wasm';
import { useMemo, useState } from 'react';

import { useWasm } from '../lib/wasm';
import { Editor } from './editor';
import { Section } from './section';
import { Trouble } from './trouble';

const MISTAKES = [
  {
    name: 'old habits',
    source: '(define (greet name)\n  "hello, {name}")\n\ngreet("Ada")\n',
  },
  {
    name: 'a missing bracket',
    source: '(define (double x)\n  (* x 2)\n\n(define (half x)\n  (/ x 2))\n',
  },
  {
    name: 'the wrong kind',
    source:
      '(define prices [3 "4" 5])\n\n(define (total prices)\n  (fold prices 0 (fn (sum price) (+ sum price))))\n\n(print (total prices))\n',
  },
  {
    name: 'a key that isn’t there',
    source:
      '(define user {name: "Ada" age: 36})\n\n(print "{user.name} lives in {user.city}")\n',
  },
  {
    name: 'too soon',
    source: '(print total)\n\n(define total (+ 1 2))\n',
  },
];

export function Mistakes() {
  const ready = useWasm();
  const [mistake, setMistake] = useState(MISTAKES[0]);
  const [source, setSource] = useState(MISTAKES[0].source);

  const execution = useMemo(
    () => (ready ? run(source) : { output: '', problems: [] }),
    [ready, source]
  );

  return (
    <Section
      title='Errors that point at the problem.'
      text='These are real programs with real mistakes in them. Fix one and it runs.'
    >
      <div className='-ml-3 flex flex-wrap gap-1'>
        {MISTAKES.map((option) => (
          <button
            key={option.name}
            type='button'
            aria-pressed={option === mistake}
            className='tab'
            onClick={() => {
              setMistake(option);
              setSource(option.source);
            }}
          >
            {option.name}
          </button>
        ))}
      </div>
      <div className='mt-7 min-h-[190px]'>
        <Editor
          label='Program with a mistake'
          onChange={setSource}
          problems={execution.problems}
          source={source}
        />
      </div>
      <div className='min-h-12'>
        <Trouble problems={execution.problems} />
        <pre className='code text-mint'>{execution.output}</pre>
      </div>
    </Section>
  );
}
