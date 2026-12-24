import type { Execution } from 'fy-wasm';
import { useState } from 'react';

import { example } from '../lib/examples';
import { execute } from '../lib/execute';
import { pack } from '../lib/program';
import { BASE } from '../lib/site';
import { Code } from './code';
import { Output } from './output';
import { Panel } from './panel';
import { Section } from './section';

const NAMES = ['adventure', 'game-of-life', 'words', 'json', 'guess'];

export function Taste() {
  const [name, setName] = useState(NAMES[0]);
  const [execution, setExecution] = useState<Execution>();
  const [busy, setBusy] = useState(false);

  const program = example(name);

  const run = async () => {
    setBusy(true);
    setExecution(await execute(program));
    setBusy(false);
  };

  const open = async () => {
    window.location.href = `${BASE}playground/#${await pack(program)}`;
  };

  return (
    <Section
      title='Examples'
      text='Complete programs from the repository. They run as tests on every change.'
    >
      <div className='flex flex-wrap gap-1'>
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
      <div className='mt-4 grid grid-cols-[minmax(0,1fr)] gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(0,350px)]'>
        <Panel title={`${name}.fy`}>
          <Code className='p-5' source={program.source} />
        </Panel>
        <div className='self-start lg:sticky lg:top-6'>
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
            <Panel className='mt-4' title='Output'>
              <Output execution={execution} />
            </Panel>
          )}
        </div>
      </div>
    </Section>
  );
}
