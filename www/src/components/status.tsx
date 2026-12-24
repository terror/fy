import { BASE, REPOSITORY } from '../lib/site';
import { Logo } from './logo';
import { Section } from './section';

const LISTS = [
  {
    items: [
      'The language: functions, patterns, structs, errors and modules',
      'Lending your structs to scripts',
      'A limit on how long a script may run',
      'A formatter with no options',
      'A language server for your editor',
    ],
    name: 'Works today',
  },
  {
    items: [
      'Your own macros',
      'Published benchmarks against other lisps',
      'Changing a running program from a REPL',
      'Recording a run and stepping backwards from a bug',
      'A compiler to machine code',
    ],
    name: 'Not yet',
  },
];

export function Status() {
  return (
    <>
      <Section
        title='Where it’s at.'
        text='fy is young. Here is what you can use now, and what we are working towards.'
      >
        <div className='grid gap-12 md:grid-cols-2'>
          {LISTS.map(({ items, name }) => (
            <div key={name}>
              <h3 className='text-[22px] font-extrabold'>{name}</h3>
              <ul className='text-haze mt-4 space-y-2.5 text-[17px] leading-[1.5]'>
                {items.map((item) => (
                  <li key={item}>{item}</li>
                ))}
              </ul>
            </div>
          ))}
        </div>
      </Section>
      <footer className='flex flex-wrap items-center justify-between gap-8'>
        <a
          href={`${BASE}docs/start/install/`}
          className='shout text-[clamp(34px,5vw,56px)]'
        >
          Take one home <Logo size={44} />
        </a>
        <a href={REPOSITORY} className='text-haze hover:text-cream py-3'>
          github.com/terror/fy
        </a>
      </footer>
    </>
  );
}
