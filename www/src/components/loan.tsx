import { Loan as Host, type View } from 'fy-wasm';
import { useEffect, useRef, useState } from 'react';

import { useWasm } from '../lib/wasm';
import script from '../scripts/loan.fy?raw';
import { Code } from './code';
import { Editor } from './editor';
import { Section } from './section';
import { Trouble } from './trouble';

const RUST = `let mut window = Window::new();

vm.scope(|scope| {
  scope.lend("window", &mut window)?;

  let press = scope.global("press")?;

  scope.call(press, &[])
})?;

window.title = "mine again".into();`;

const START: View = { count: 0, hue: 40, problems: [], title: 'untitled' };

export function Loan() {
  const ready = useWasm();
  const host = useRef<Host>(null);
  const [source, setSource] = useState(script);
  const [view, setView] = useState(START);

  useEffect(() => {
    if (!ready) return;

    const loan = new Host();

    host.current = loan;

    return () => {
      host.current = null;
      loan.free();
    };
  }, [ready]);

  useEffect(() => {
    if (!ready) return;

    const timer = window.setTimeout(
      () => setView(host.current!.load(source)),
      200
    );

    return () => window.clearTimeout(timer);
  }, [ready, source]);

  const press = (lent: boolean) => {
    if (host.current) setView(host.current.call(lent));
  };

  return (
    <Section
      title='Lend it. Take it back.'
      text='Give a script a plain mutable borrow of your own struct: no wrappers, no cloning, no shared ownership. When the scope ends, so does the loan. A script that kept a copy gets an error, not your memory.'
    >
      <div className='grid grid-cols-[minmax(0,1fr)] gap-10 lg:grid-cols-[minmax(0,1fr)_minmax(0,1fr)]'>
        <div className='space-y-10'>
          <Code language='rust' source={RUST} />
          <Editor
            label='Script that changes the window'
            onChange={setSource}
            problems={view.problems}
            source={source}
          />
        </div>
        <div>
          <div
            className='rounded-[22px] p-3 transition-colors duration-300'
            style={{ background: `oklch(0.8 0.13 ${view.hue})` }}
          >
            <p className='text-plum px-2 pb-3 text-[15px] font-bold'>
              {view.title}
            </p>
            <div className='bg-night grid h-[230px] place-items-center rounded-[14px]'>
              <span className='shout text-[110px] tabular-nums'>
                {view.count}
              </span>
            </div>
          </div>
          <div className='mt-6 flex flex-wrap gap-3'>
            <button
              type='button'
              className='button button-glow'
              onClick={() => press(true)}
            >
              Call it with the window lent
            </button>
            <button
              type='button'
              className='button button-plain'
              onClick={() => press(false)}
            >
              Call it after
            </button>
          </div>
          <div className='mt-5 min-h-12'>
            <Trouble problems={view.problems} />
          </div>
        </div>
      </div>
    </Section>
  );
}
