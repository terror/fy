import type { Problem } from 'fy-wasm';
import { useState } from 'react';

import { BASE } from '../lib/site';
import follow from '../scripts/follow.fy?raw';
import spell from '../scripts/spell.fy?raw';
import together from '../scripts/together.fy?raw';
import wave from '../scripts/wave.fy?raw';
import { Editor } from './editor';
import { Meadow } from './meadow';
import { Nav } from './nav';
import { Trouble } from './trouble';

const FLIGHTS = [
  {
    name: 'together',
    note: 'A bug that sees a flash hurries towards its own. Wait half a minute and they all fall into step. Nobody is in charge.',
    source: together,
  },
  {
    name: 'follow',
    note: 'Move your pointer around the field.',
    source: follow,
  },
  { name: 'wave', note: 'Each bug glows by where it stands.', source: wave },
  { name: 'spell', note: 'Everyone has a place to be.', source: spell },
];

const still = () =>
  window.matchMedia('(prefers-reduced-motion: reduce)').matches;

export function Hero() {
  const [flight, setFlight] = useState(FLIGHTS[0]);
  const [source, setSource] = useState(FLIGHTS[0].source);
  const [problems, setProblems] = useState<Problem[]>([]);
  const [flying, setFlying] = useState(() => !still());
  const [sound, setSound] = useState(false);

  return (
    <header className='dusk relative min-h-svh overflow-hidden pb-56'>
      <Meadow
        flying={flying}
        onProblems={setProblems}
        sound={sound}
        source={source}
      />
      <Nav dusk />
      <div className='relative mx-auto grid max-w-[1180px] grid-cols-[minmax(0,1fr)] gap-12 px-5 pt-8 md:pt-14 lg:grid-cols-[minmax(0,1fr)_minmax(0,500px)] lg:gap-14'>
        <div className='text-plum'>
          <h1 className='shout text-[clamp(46px,7.4vw,92px)]'>
            A lisp that lives inside your Rust programs.
          </h1>
          <p className='mt-6 max-w-[44ch] text-[19px] leading-[1.5] font-medium text-pretty'>
            Every firefly out there is a Rust struct. Sixty times a second it is
            lent to the script next door, then taken back. Change the script and
            see what they do.
          </p>
          <div className='mt-7 flex flex-wrap gap-3'>
            <a href={`${BASE}playground/`} className='button button-glow'>
              Try it
            </a>
            <a href={`${BASE}docs/`} className='button button-plain'>
              Read the docs
            </a>
          </div>
          <p className='mt-6 max-w-[44ch] text-[15px] leading-[1.5]'>
            <strong>Early pre-alpha.</strong> Things will change and break, so
            please don’t use it in production.
          </p>
        </div>
        <div className='bg-night/92 text-cream self-start rounded-[22px] p-3 shadow-[0_24px_60px_#2a123655]'>
          <div className='flex flex-wrap items-center gap-1'>
            {FLIGHTS.map((option) => (
              <button
                key={option.name}
                type='button'
                aria-pressed={option === flight}
                className='tab'
                onClick={() => {
                  setFlight(option);
                  setSource(option.source);
                }}
              >
                {option.name}
              </button>
            ))}
          </div>
          <div className='h-[250px] overflow-auto px-3 py-4'>
            <Editor
              label='Script that flies the fireflies'
              onChange={setSource}
              problems={problems}
              source={source}
            />
          </div>
          <div className='min-h-[66px] px-3 text-[14px] leading-[1.5]'>
            {problems.length > 0 ? (
              <Trouble problems={problems} />
            ) : (
              <p className='text-haze'>{flight.note}</p>
            )}
          </div>
          <div className='flex gap-1'>
            <button
              type='button'
              className='tab'
              onClick={() => setFlying(!flying)}
            >
              {flying ? 'Pause' : 'Let them fly'}
            </button>
            <button
              type='button'
              aria-pressed={sound}
              className='tab'
              onClick={() => setSound(!sound)}
            >
              Sound {sound ? 'on' : 'off'}
            </button>
          </div>
        </div>
      </div>
    </header>
  );
}
