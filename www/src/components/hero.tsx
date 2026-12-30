import { run } from 'fy-wasm';
import { useMemo, useState } from 'react';

import { BASE } from '../lib/site';
import { useWasm } from '../lib/wasm';
import shapes from '../scripts/shapes.fy?raw';
import { Editor } from './editor';
import { Nav } from './nav';
import { Output } from './output';
import { Panel } from './panel';
import { Start } from './start';

export function Hero() {
  const ready = useWasm();
  const [source, setSource] = useState(shapes.trimEnd());

  const execution = useMemo(
    () => (ready ? run(source, '') : { output: '', problems: [] }),
    [ready, source]
  );

  return (
    <header>
      <Nav />
      <div className='mx-auto grid max-w-[1080px] grid-cols-[minmax(0,1fr)] gap-12 px-5 pt-14 md:pt-24 lg:grid-cols-[minmax(0,1fr)_minmax(0,500px)] lg:gap-16'>
        <div>
          <h1 className='heading text-[clamp(34px,4.4vw,50px)]'>
            An embeddable lisp for Rust
          </h1>
          <p className='text-haze mt-5 max-w-[46ch] text-[18px] leading-[1.6] text-pretty'>
            fy is a small scripting language for Rust programs. Scripts work
            directly on your own structs through ordinary mutable borrows,
            without cloning or wrapping them.
          </p>
          <div className='mt-8 flex flex-wrap gap-3'>
            <a href={`${BASE}docs/`} className='button button-glow'>
              Documentation
            </a>
            <a href={`${BASE}playground/`} className='button button-plain'>
              Playground
            </a>
          </div>
          <Start />
          <p className='text-haze mt-8 max-w-[46ch] text-[15px] leading-[1.6]'>
            fy is pre-alpha software. Expect breaking changes, and don’t use it
            in production yet.
          </p>
        </div>
        <Panel className='self-start' title='Edit this program'>
          <Editor
            label='Example program'
            onChange={setSource}
            problems={execution.problems}
            source={source}
          />
          <div className='border-line min-h-[92px] border-t'>
            <Output execution={execution} />
          </div>
        </Panel>
      </div>
    </header>
  );
}
