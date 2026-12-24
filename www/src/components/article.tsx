import type { Docs, Page } from '../lib/docs';
import { url } from '../lib/route';
import { Prose } from './prose';

export function Article({ docs, page }: { docs: Docs; page: Page }) {
  const next = docs.pages[docs.pages.indexOf(page) + 1];

  return (
    <div className='mx-auto grid max-w-[1080px] grid-cols-[minmax(0,1fr)] gap-x-20 px-5 pt-8 pb-28 md:grid-cols-[210px_minmax(0,720px)] md:pt-14'>
      <nav
        aria-label='Documentation'
        className='sticky top-8 hidden self-start md:block'
      >
        {docs.sections.map(({ name, pages }) => (
          <div key={name} className='mb-7'>
            <h2 className='text-dim text-[15px] font-bold'>{name}</h2>
            <ul className='mt-1'>
              {pages.map(({ slug, title }) => (
                <li key={slug}>
                  <a
                    href={url(slug)}
                    aria-current={slug === page.slug ? 'page' : undefined}
                    className='text-haze hover:text-cream aria-[current]:text-glow flex min-h-9 items-center text-[16px] aria-[current]:font-bold'
                  >
                    {title}
                  </a>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </nav>
      <main>
        <a
          href={url('')}
          className='text-haze mb-4 inline-flex min-h-11 items-center md:hidden'
        >
          All documentation
        </a>
        <Prose key={page.slug} page={page} />
        <a href={url(next?.slug ?? '')} className='group mt-20 block'>
          <span className='text-haze block text-[16px]'>
            {next ? 'Next' : 'End of the documentation'}
          </span>
          <span className='heading mt-1 block text-[22px] underline-offset-4 group-hover:underline'>
            {next?.title ?? 'All documentation'}
          </span>
        </a>
      </main>
    </div>
  );
}
