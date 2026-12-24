import { RELEASES } from '../lib/changelog';
import { Nav } from './nav';

const PHASES = [0, 0.3, 0.55, 0.8, 1, -0.8, -0.55, -0.3];

function Moon({ index }: { index: number }) {
  const phase = PHASES[index % PHASES.length];

  return (
    <svg viewBox='0 0 40 40' className='size-16 md:size-24' aria-hidden='true'>
      <defs>
        <clipPath id={`moon-${index}`}>
          <circle cx='20' cy='20' r='18' />
        </clipPath>
      </defs>
      <circle cx='20' cy='20' r='18' className='fill-glow' />
      <circle
        cx={20 + phase * 36}
        cy='20'
        r='18'
        clipPath={`url(#moon-${index})`}
        className={phase === 1 ? 'fill-none' : 'fill-raised'}
      />
    </svg>
  );
}

export function Changelog() {
  return (
    <>
      <Nav current='changelog' />
      <main className='mx-auto max-w-[1180px] px-5 pt-12 pb-28'>
        <h1 className='shout text-[clamp(46px,8vw,92px)]'>Changelog</h1>
        <div className='mt-16 space-y-24'>
          {RELEASES.map(({ groups, name }, index) => (
            <section
              key={name}
              className='grid gap-x-12 gap-y-6 md:grid-cols-[96px_minmax(0,1fr)]'
            >
              <Moon index={RELEASES.length - index} />
              <div>
                <h2 className='text-[34px] font-extrabold tracking-[-0.02em]'>
                  {name}
                </h2>
                {groups.map(({ items, name }) => (
                  <div key={name} className='prose mt-6'>
                    <h3>{name}</h3>
                    <ul>
                      {items.map((item) => (
                        <li
                          key={item}
                          dangerouslySetInnerHTML={{ __html: item }}
                        />
                      ))}
                    </ul>
                  </div>
                ))}
              </div>
            </section>
          ))}
        </div>
      </main>
    </>
  );
}
