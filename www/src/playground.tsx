import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { Playground } from './components/playground';
import './index.css';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <Playground />
  </StrictMode>
);
