import { type MouseEvent, useSyncExternalStore } from 'react';

import { BASE } from './site';

const ROOT = `${BASE}docs/`;

const subscribe = (change: () => void) => {
  window.addEventListener('popstate', change);
  return () => window.removeEventListener('popstate', change);
};

const current = () =>
  window.location.pathname.slice(ROOT.length).replace(/\/$/, '');

export const url = (slug: string) => (slug ? `${ROOT}${slug}/` : ROOT);

export const useRoute = () => useSyncExternalStore(subscribe, current);

export function follow(event: MouseEvent) {
  const link = (event.target as Element).closest('a');

  if (!link || event.button !== 0) return;
  if (event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  if (link.origin !== window.location.origin) return;
  if (!link.pathname.startsWith(ROOT)) return;
  if (link.pathname === window.location.pathname) return;

  event.preventDefault();
  window.history.pushState(null, '', link.href);
  window.dispatchEvent(new PopStateEvent('popstate'));
  window.scrollTo({ behavior: 'instant', top: 0 });
}
