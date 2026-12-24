import { BASE, REPOSITORY } from '../lib/site';
import { Section } from './section';

const LISTS = [
  {
    items: [
      'The language: functions, patterns, structs, errors and modules',
      'Macros that never confuse their names with yours',
      'Lending your structs to scripts',
      'Limits on how long a script may run and what memory it may use',
      'A formatter with no options',
      'A language server for your editor',
      'Published benchmarks against other lisps',
    ],
    name: 'Works today',
  },
  {
    items: [
      'Changing a running program from a REPL',
      'Recording a run and stepping backwards from a bug',
      'A compiler to machine code',
    ],
    name: 'Planned',
  },
];

export function Status() {
  return (
    <>
      <Section
        title='Project status'
        text='What you can use now, and what is planned.'
      >
        <div className='grid gap-12 md:grid-cols-2'>
          {LISTS.map(({ items, name }) => (
            <div key={name}>
              <h3 className='text-[18px] font-semibold'>{name}</h3>
              <ul className='text-haze mt-4 space-y-2.5 text-[16px] leading-[1.5]'>
                {items.map((item) => (
                  <li key={item}>{item}</li>
                ))}
              </ul>
            </div>
          ))}
        </div>
      </Section>
      <footer className='border-line flex flex-wrap items-center gap-x-8 border-t pt-6 text-[15px]'>
        <a
          href={`${BASE}docs/start/install/`}
          className='text-haze hover:text-cream py-3'
        >
          Install fy
        </a>
        <a
          href={`${BASE}changelog/`}
          className='text-haze hover:text-cream py-3'
        >
          Changelog
        </a>
        <a href={REPOSITORY} className='text-haze hover:text-cream py-3'>
          github.com/terror/fy
        </a>
      </footer>
    </>
  );
}
