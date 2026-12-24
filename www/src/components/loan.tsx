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

window.title = "back in Rust".into();`;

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
      title='Lend your own data to a script'
      text='A script gets a mutable borrow of your struct for the length of one scope. Afterwards the struct is yours again, and a script that still refers to it gets an error.'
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
          <table className='mono w-full text-[15px]'>
            <caption className='text-haze pb-3 text-left font-sans'>
              The Rust struct, after each call
            </caption>
            <tbody>
              {[
                ['count', view.count],
                ['hue', view.hue],
                ['title', JSON.stringify(view.title)],
              ].map(([name, value]) => (
                <tr key={name} className='border-line border-t'>
                  <th className='text-sky w-28 py-3 text-left font-normal'>
                    {name}
                  </th>
                  <td className='py-3'>{value}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <div className='mt-6 flex flex-wrap gap-3'>
            <button
              type='button'
              className='button button-glow'
              onClick={() => press(true)}
            >
              Call while lent
            </button>
            <button
              type='button'
              className='button button-plain'
              onClick={() => press(false)}
            >
              Call after the scope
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
