import { BASE, REPOSITORY } from '../lib/site';
import { Section } from './section';

const GROUPS = [
  {
    items: [
      {
        name: 'Language',
        page: 'start/tour',
        text: 'Functions, patterns, structs, errors and modules.',
      },
      {
        name: 'Macros',
        page: 'language/macros',
        text: 'Patterns and templates that never confuse their names with yours.',
      },
      {
        name: 'Lending',
        page: 'embedding/lending',
        text: 'Scripts change your structs through a mutable borrow.',
      },
      {
        name: 'Limits',
        page: 'embedding/limits',
        text: 'Decide how long a script may run and how much memory it may use.',
      },
      {
        name: 'Live repair',
        page: 'embedding/live',
        text: 'Change a program while it runs, and carry on after an error.',
      },
      {
        name: 'Time travel',
        page: 'embedding/recording',
        text: 'Record a run and step backwards from a bug.',
      },
      {
        name: 'Library',
        page: 'reference/library',
        text: 'JSON, text, files, tests and more, ready to import.',
      },
      {
        name: 'Tools',
        page: 'reference/tools',
        text: 'A REPL, a formatter with no options and a language server.',
      },
      {
        name: 'Editors',
        page: 'reference/tools',
        text: 'A VS Code extension, and anything that speaks the language server protocol.',
      },
      {
        name: 'Machine code',
        page: 'embedding/speed',
        text: 'Busy functions are compiled while the script runs.',
      },
      {
        name: 'Benchmarks',
        page: 'reference/benchmarks',
        text: 'Measured against Steel, Rhai and Lua.',
      },
    ],
    name: 'Works today',
  },
  {
    items: [
      {
        name: 'Executables',
        text: 'Turn a program into a single file you can share.',
      },
    ],
    name: 'Planned',
  },
];

type RowProps = { name: string; page?: string; text: string };

function Row({ name, page, text }: RowProps) {
  const layout =
    'grid gap-x-8 gap-y-1 py-3.5 sm:grid-cols-[150px_minmax(0,1fr)_auto]';

  const content = (
    <>
      <span className='group-hover:text-glow font-semibold'>{name}</span>
      <span className='text-haze'>{text}</span>
    </>
  );

  return page ? (
    <a href={`${BASE}docs/${page}/`} className={`group ${layout}`}>
      {content}
      <span
        aria-hidden
        className='text-dim group-hover:text-glow hidden sm:block'
      >
        →
      </span>
    </a>
  ) : (
    <div className={layout}>{content}</div>
  );
}

export function Status() {
  return (
    <>
      <Section
        title='Project status'
        text='What you can use now, and what is planned.'
      >
        <div className='space-y-12'>
          {GROUPS.map(({ items, name }) => (
            <div
              key={name}
              className='grid gap-x-12 gap-y-4 lg:grid-cols-[180px_minmax(0,1fr)]'
            >
              <h3 className='text-[18px] font-semibold lg:pt-3.5'>{name}</h3>
              <ul className='border-line divide-line divide-y border-y text-[16px] leading-[1.5]'>
                {items.map((item) => (
                  <li key={item.name}>
                    <Row {...item} />
                  </li>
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
