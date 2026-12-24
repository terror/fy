import type { Docs } from '../lib/docs';
import { url } from '../lib/route';

export function Contents({ docs }: { docs: Docs }) {
  return (
    <main className='mx-auto max-w-[1080px] px-5 pt-12 pb-28'>
      <h1 className='heading text-[clamp(32px,4vw,44px)]'>{docs.title}</h1>
      <p className='text-haze mt-5 max-w-[56ch] text-[18px] leading-[1.6]'>
        {docs.detail}
      </p>
      <div className='mt-12 grid gap-x-16 gap-y-14 md:grid-cols-2'>
        {docs.sections.map(({ name, pages }) => (
          <section key={name}>
            <h2 className='text-dim text-[15px] font-semibold'>{name}</h2>
            <ul className='mt-3'>
              {pages.map(({ detail, slug, title }) => (
                <li key={slug}>
                  <a href={url(slug)} className='group block py-3'>
                    <span className='block text-[18px] font-semibold underline-offset-4 group-hover:underline'>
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
