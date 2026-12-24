import type { Docs } from '../lib/docs';
import { url } from '../lib/route';

export function Contents({ docs }: { docs: Docs }) {
  return (
    <main className='mx-auto max-w-[1180px] px-5 pt-12 pb-28'>
      <h1 className='shout text-[clamp(46px,8vw,92px)]'>{docs.title}</h1>
      <p className='text-haze mt-5 max-w-[56ch] text-[18px] leading-[1.6]'>
        {docs.detail}
      </p>
      <div className='mt-16 grid gap-x-16 gap-y-14 md:grid-cols-2'>
        {docs.sections.map(({ name, pages }) => (
          <section key={name}>
            <h2 className='text-glow text-[22px] font-extrabold'>{name}</h2>
            <ul className='mt-3'>
              {pages.map(({ detail, slug, title }) => (
                <li key={slug}>
                  <a href={url(slug)} className='group block py-3'>
                    <span className='block text-[20px] font-bold underline-offset-4 group-hover:underline'>
                      {title}
                    </span>
                    <span className='text-haze mt-1 block text-[16px] leading-[1.5]'>
                      {detail}
                    </span>
                  </a>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
    </main>
  );
}
