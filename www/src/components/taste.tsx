import { useState } from 'react';

import { example } from '../lib/examples';
import { useExecution } from '../lib/execution';
import { pack } from '../lib/program';
import { BASE } from '../lib/site';
import { Code } from './code';
import { Output } from './output';
import { Panel } from './panel';
import { Run } from './run';
import { Section } from './section';

const NAMES = ['adventure', 'game-of-life', 'words', 'json', 'guess'];

export function Taste() {
  const [name, setName] = useState(NAMES[0]);
  const { busy, execution, reset, start, stop } = useExecution();

  const program = example(name);

  const open = async () => {
    window.location.href = `${BASE}playground/#${await pack(program)}`;
  };

  return (
    <Section
      title='Examples'
      text='Complete programs from the repository. They are tested on every change.'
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
              reset();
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
            <Run busy={busy} onRun={() => start(program)} onStop={stop} />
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
