import { RELEASES } from '../lib/changelog';
import { Nav } from './nav';

export function Changelog() {
  return (
    <>
      <Nav current='changelog' />
      <main className='mx-auto max-w-[1080px] px-5 pt-12 pb-28'>
        <h1 className='heading text-[clamp(32px,4vw,44px)]'>Changelog</h1>
        <div className='mt-12 max-w-[720px] space-y-16'>
          {RELEASES.map(({ groups, name }) => (
            <section key={name}>
              <h2
                className='heading text-[26px]'
                dangerouslySetInnerHTML={{ __html: name }}
              />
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
            </section>
          ))}
        </div>
      </main>
    </>
  );
}
