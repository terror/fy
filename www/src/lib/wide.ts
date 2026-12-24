import { useSyncExternalStore } from 'react';

const query = window.matchMedia('(width >= 64rem)');

const subscribe = (change: () => void) => {
  query.addEventListener('change', change);

  return () => query.removeEventListener('change', change);
};

export const useWide = () =>
  useSyncExternalStore(subscribe, () => query.matches);
