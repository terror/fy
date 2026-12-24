import { type Execution, check, format } from 'fy-wasm';
import { useCallback, useEffect, useState } from 'react';

import { EXAMPLES, example } from '../lib/examples';
import { execute } from '../lib/execute';
import { type Program, pack, unpack } from '../lib/program';
import { useWasm } from '../lib/wasm';
import { Editor } from './editor';
import { Menu } from './menu';
import { Nav } from './nav';
import { Output } from './output';
import { Trouble } from './trouble';
import { Workspace } from './workspace';

const KEY = 'fy-playground';
const INPUT_KEY = 'fy-playground-input';
const CHECK_DELAY = 250;

const saved = () => localStorage.getItem(KEY) ?? example('adventure').source;

const savedInput = () => localStorage.getItem(INPUT_KEY) ?? '';

export function Playground() {
  const ready = useWasm();
  const [source, setSource] = useState(saved);
  const [input, setInput] = useState(savedInput);
  const [execution, setExecution] = useState<Execution>();
  const [problems, setProblems] = useState<Execution['problems']>([]);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState('');

  const change = useCallback((source: string) => {
    setSource(source);
    setProblems([]);
    localStorage.setItem(KEY, source);
  }, []);

  const changeInput = useCallback((input: string) => {
    setInput(input);
    localStorage.setItem(INPUT_KEY, input);
  }, []);

  const load = useCallback(
    ({ input, source }: Program) => {
      change(source);
      changeInput(input);
      setExecution(undefined);
    },
    [change, changeInput]
  );

  useEffect(() => {
    const open = () => {
      const hash = window.location.hash.slice(1);

      if (!hash) return;

      unpack(hash)
        .then(load)
        .catch(() => setNotice('That link is broken.'));
    };

    open();
    window.addEventListener('hashchange', open);

    return () => window.removeEventListener('hashchange', open);
  }, [load]);

  useEffect(() => {
    if (!ready) return;

    const timer = window.setTimeout(() => {
      const { problems } = check(source);

      if (problems.length > 0) setProblems(problems);
    }, CHECK_DELAY);

    return () => window.clearTimeout(timer);
  }, [ready, source]);

  const run = async () => {
    if (busy) return;

    setBusy(true);
    setNotice('');

    const execution = await execute({ input, source });

    setExecution(execution);
    setProblems(execution.problems);
    setBusy(false);
  };

  const tidy = () => {
    const formatted = format(source);

    if (formatted === undefined) {
      setNotice('Fix the errors first, then it can be formatted.');
    } else {
      change(formatted);
      setNotice('');
    }
  };

  const share = async () => {
    window.history.replaceState(null, '', `#${await pack({ input, source })}`);

    try {
      await navigator.clipboard.writeText(window.location.href);
      setNotice('Link copied.');
    } catch {
      setNotice('The link is in your address bar.');
    }
  };

  return (
    <div className='flex h-svh min-h-[600px] flex-col'>
      <Nav current='playground' />
      <main className='mx-auto flex min-h-0 w-full max-w-[1080px] flex-1 flex-col px-5 pt-3 pb-5'>
        <div className='flex flex-wrap items-center gap-2 sm:gap-3'>
          <button
            type='button'
            className='button button-glow'
            disabled={!ready || busy}
            onClick={run}
          >
            {busy ? 'Running' : 'Run'}
          </button>
          <button
            type='button'
            className='button button-plain'
            disabled={!ready}
            onClick={tidy}
          >
            Format
          </button>
          <button type='button' className='button button-plain' onClick={share}>
            Share
          </button>
          <Menu
            items={EXAMPLES.map(({ name }) => name)}
            label='Examples'
            onSelect={(name) => load(example(name))}
          />
          <p role='status' className='text-haze text-[15px]'>
            {notice}
          </p>
        </div>
        <div className='mt-5 flex min-h-0 flex-1'>
          <Workspace
            input={
              <textarea
                aria-label='Input'
                className='mono placeholder:text-dim block h-full w-full resize-none px-5 py-4 text-[15px] leading-[1.65] outline-none'
                onChange={({ target }) => changeInput(target.value)}
                onKeyDown={(event) => {
                  if (
                    event.key === 'Enter' &&
                    (event.metaKey || event.ctrlKey)
                  ) {
                    event.preventDefault();
                    run();
                  }
                }}
                placeholder='Each line here answers one (read-line)'
                spellCheck={false}
                value={input}
              />
            }
            output={
              execution ? (
                <Output execution={execution} />
              ) : (
                <div className='space-y-4 p-5'>
                  <p className='text-haze text-[15px] leading-[1.6]'>
                    Press Run, or Ctrl or ⌘ with Enter.
                  </p>
                  <Trouble problems={problems} />
                </div>
              )
            }
            program={
              <Editor
                label='Program'
                numbers
                onChange={change}
                onRun={run}
                problems={problems}
                source={source}
              />
            }
          />
        </div>
      </main>
    </div>
  );
}
