import { useEffect } from 'react';

import { DOCS } from '../lib/pages';
import { follow, useRoute } from '../lib/route';
import { Article } from './article';
import { Contents } from './contents';
import { Nav } from './nav';

export function Documentation() {
  const route = useRoute();
  const page = DOCS.pages.find(({ slug }) => slug === route);

  useEffect(() => {
    document.title = `${page?.title ?? DOCS.title} · fy`;
  }, [page]);

  return (
    <div onClick={follow}>
      <Nav current='docs' />
      {page ? <Article docs={DOCS} page={page} /> : <Contents docs={DOCS} />}
    </div>
  );
}
