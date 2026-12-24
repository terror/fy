import { type Execution, check, format } from 'fy-wasm';
import { useCallback, useEffect, useState } from 'react';

import { EXAMPLES, example } from '../lib/examples';
import { execute } from '../lib/execute';
import { decode, encode } from '../lib/share';
import { useWasm } from '../lib/wasm';
import { Editor } from './editor';
import { Logo } from './logo';
import { Nav } from './nav';
import { Trouble } from './trouble';

const KEY = 'fy-playground';
const CHECK_DELAY = 250;

const saved = () => localStorage.getItem(KEY) ?? example('adventure');

export function Playground() {
  const ready = useWasm();
  const [source, setSource] = useState(saved);
  const [execution, setExecution] = useState<Execution>();
  const [problems, setProblems] = useState<Execution['problems']>([]);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState('');

  const change = useCallback((source: string) => {
    setSource(source);
    setProblems([]);
    localStorage.setItem(KEY, source);
  }, []);

  useEffect(() => {
    const open = () => {
      const hash = window.location.hash.slice(1);

      if (!hash) return;

      decode(hash)
        .then(change)
        .catch(() => setNotice('That link is broken.'));
    };

    open();
    window.addEventListener('hashchange', open);

    return () => window.removeEventListener('hashchange', open);
  }, [change]);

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

    const execution = await execute(source);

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
    window.history.replaceState(null, '', `#${await encode(source)}`);

    try {
      await navigator.clipboard.writeText(window.location.href);
      setNotice('Link copied.');
    } catch {
      setNotice('The link is in your address bar.');
    }
  };

  return (
    <div className='flex min-h-svh flex-col lg:h-svh'>
      <Nav current='playground' />
      <main className='mx-auto flex min-h-0 w-full max-w-[1180px] flex-1 flex-col px-5 pb-5'>
        <div className='flex flex-wrap items-center gap-3'>
          <button
            type='button'
            className='button button-glow'
            disabled={!ready || busy}
            onClick={run}
          >
            <Logo busy={busy} size={16} />
            Run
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
          <select
            aria-label='Load an example'
            className='button button-plain'
            value=''
            onChange={({ target }) => {
              change(example(target.value));
              setExecution(undefined);
            }}
          >
            <option value='' disabled>
              Examples
            </option>
            {EXAMPLES.map(({ name }) => (
              <option key={name}>{name}</option>
            ))}
          </select>
          <p role='status' className='text-haze text-[15px]'>
            {notice}
          </p>
        </div>
        <div className='mt-5 grid min-h-0 flex-1 grid-cols-[minmax(0,1fr)] gap-4 lg:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]'>
          <div className='bg-field h-[60svh] min-h-0 overflow-hidden rounded-[20px] p-5 lg:h-auto'>
            <Editor
              label='Program'
              numbers
              onChange={change}
              onRun={run}
              problems={problems}
              source={source}
            />
          </div>
          <div className='bg-field min-h-[200px] overflow-auto rounded-[20px] p-5'>
            {execution ? (
              <>
                <pre className='code text-mint'>{execution.output}</pre>
                {execution.value && (
                  <pre className='code text-haze'>{execution.value}</pre>
                )}
                <Trouble problems={execution.problems} />
              </>
            ) : (
              <>
                <p className='text-haze text-[16px] leading-[1.6]'>
                  Output lands here. Run with the button, or with Ctrl or ⌘ and
                  Enter.
                </p>
                <div className='mt-4'>
                  <Trouble problems={problems} />
                </div>
              </>
            )}
          </div>
        </div>
      </main>
    </div>
  );
}
