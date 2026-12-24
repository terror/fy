import type { Execution } from 'fy-wasm';
import { useState } from 'react';

import { example } from '../lib/examples';
import { execute } from '../lib/execute';
import { encode } from '../lib/share';
import { BASE } from '../lib/site';
import { Code } from './code';
import { Section } from './section';
import { Trouble } from './trouble';

const NAMES = ['adventure', 'words', 'json', 'router', 'config'];

export function Taste() {
  const [name, setName] = useState(NAMES[0]);
  const [execution, setExecution] = useState<Execution>();
  const [busy, setBusy] = useState(false);

  const source = example(name);

  const run = async () => {
    setBusy(true);
    setExecution(await execute(source));
    setBusy(false);
  };

  const open = async () => {
    window.location.href = `${BASE}playground/#${await encode(source)}`;
  };

  return (
    <Section
      title='Small programs, whole.'
      text='Nothing here is trimmed to look good. These are the examples from the repository, and they run as tests on every change.'
    >
      <div className='-ml-3 flex flex-wrap gap-1'>
        {NAMES.map((option) => (
          <button
            key={option}
            type='button'
            aria-pressed={option === name}
            className='tab'
            onClick={() => {
              setName(option);
              setExecution(undefined);
            }}
          >
            {option}
          </button>
        ))}
      </div>
      <div className='mt-7 grid grid-cols-[minmax(0,1fr)] gap-10 lg:grid-cols-[minmax(0,1fr)_minmax(0,400px)]'>
        <Code source={source} />
        <div className='self-start lg:sticky lg:top-8'>
          <div className='flex flex-wrap gap-3'>
            <button
              type='button'
              className='button button-glow'
              disabled={busy}
              onClick={run}
            >
              Run
            </button>
            <button
              type='button'
              className='button button-plain'
              onClick={open}
            >
              Open in the playground
            </button>
          </div>
          {execution && (
            <div className='mt-6'>
              <pre className='code text-mint'>{execution.output}</pre>
              <Trouble problems={execution.problems} />
            </div>
          )}
        </div>
      </div>
    </Section>
  );
}
