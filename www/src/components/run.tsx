type Props = {
  busy: boolean;
  disabled?: boolean;
  onRun: () => void;
  onStop: () => void;
};

export function Run({ busy, disabled, onRun, onStop }: Props) {
  return (
    <button
      type='button'
      className='button button-glow sm:min-w-[76px]'
      disabled={disabled}
      onClick={busy ? onStop : onRun}
    >
      {busy ? 'Stop' : 'Run'}
    </button>
  );
}
