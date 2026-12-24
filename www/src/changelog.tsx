import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { Changelog } from './components/changelog';
import './index.css';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <Changelog />
  </StrictMode>
);
