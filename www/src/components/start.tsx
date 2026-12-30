import { useEffect, useState } from 'react';

import { REPOSITORY } from '../lib/site';

const WAYS = [
  {
    detail: 'Paste this into your coding agent. It reads a guide to fy first.',
    name: 'Agent',
    text: `Set up fy from ${REPOSITORY} and read its skill, skills/fy/SKILL.md.`,
  },
  {
    detail: 'Installs the fy command, to run files and try things out.',
    name: 'Terminal',
    text: 'cargo install fy-cli',
  },
  {
    detail: 'Adds fy to your Rust program.',
    name: 'Rust',
    text: 'cargo add fy',
  },
];

export function Start() {
  const [way, setWay] = useState(WAYS[0]);
  const [notice, setNotice] = useState('');

  useEffect(() => {
    if (!notice) return;

    const timer = setTimeout(() => setNotice(''), 2000);

    return () => clearTimeout(timer);
  }, [notice]);

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(way.text);
      setNotice('Copied');
    } catch {
      setNotice('Select it to copy');
    }
  };

  return (
    <div className='mt-8 max-w-[520px]'>
      <div className='flex gap-1' role='group' aria-label='Ways to start'>
        {WAYS.map((option) => (
          <button
            key={option.name}
            type='button'
            aria-pressed={option === way}
            className='tab'
            onClick={() => {
              setWay(option);
              setNotice('');
            }}
          >
            {option.name}
          </button>
        ))}
      </div>
      <div className='bg-field border-line mt-2 flex min-h-[84px] items-center gap-4 rounded-[10px] border py-3 pr-3 pl-5'>
        <code className='text-cream min-w-0 flex-1 text-[14px] leading-[1.6] break-words'>
          {way.text}
        </code>
        <button
          type='button'
          className='button button-plain shrink-0'
          aria-label={`Copy: ${way.text}`}
          onClick={copy}
        >
          Copy
        </button>
      </div>
      <p aria-live='polite' className='text-haze mt-2.5 text-[14px]'>
        {notice || way.detail}
      </p>
    </div>
  );
}
