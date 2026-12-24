import { EditorView } from '@codemirror/view';

export const theme = EditorView.theme(
  {
    '&': {
      backgroundColor: 'transparent',
      color: 'var(--color-cream)',
      fontSize: '15px',
      height: '100%',
    },
    '&.cm-focused': { outline: 'none' },
    '&.cm-focused .cm-matchingBracket': {
      backgroundColor: '#e6c06a33',
      borderRadius: '3px',
    },
    '&.cm-focused .cm-nonmatchingBracket': {
      backgroundColor: '#e59aa633',
      borderRadius: '3px',
    },
    '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground':
      { backgroundColor: 'var(--color-selected)' },
    '.cm-content': { caretColor: 'var(--color-glow)', padding: '0 20px' },
    '.cm-cursor': {
      borderLeft: '2px solid var(--color-glow)',
      marginLeft: '-1px',
    },
    '.cm-diagnostic': { padding: '0' },
    '.cm-diagnostic-error': { borderLeft: 'none' },
    '.cm-gutters': {
      backgroundColor: 'var(--color-field)',
      border: 'none',
      color: 'var(--color-dim)',
    },
    '.cm-gutters ~ .cm-content': { paddingLeft: '4px' },
    '.cm-line': { padding: '0' },
    '.cm-lineNumbers .cm-gutterElement': { padding: '0 12px 0 20px' },
    '.cm-lintRange-error': {
      backgroundImage: 'none',
      textDecoration: 'underline wavy var(--color-rose) 1px',
      textDecorationSkipInk: 'none',
      textUnderlineOffset: '4px',
    },
    '.cm-scroller': {
      fontFamily: 'var(--font-mono)',
      lineHeight: '1.65',
      padding: '20px 0',
    },
    '.cm-tooltip': {
      backgroundColor: 'var(--color-raised)',
      border: '1px solid var(--color-edge)',
      borderRadius: '8px',
      boxShadow: '0 8px 24px #00000066',
      color: 'var(--color-cream)',
      fontSize: '14px',
      lineHeight: '1.5',
      maxWidth: 'min(420px, calc(100vw - 32px))',
      padding: '8px 12px',
    },
    '.cm-tooltip-lint': { margin: '0' },
  },
  { dark: true }
);
