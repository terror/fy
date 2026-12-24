import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { Documentation } from './components/documentation';
import './index.css';

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <Documentation />
  </StrictMode>
);
