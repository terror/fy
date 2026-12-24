import {
  defaultKeymap,
  history,
  historyKeymap,
  indentWithTab,
} from '@codemirror/commands';
import { bracketMatching } from '@codemirror/language';
import { type Diagnostic, setDiagnostics } from '@codemirror/lint';
import { EditorState, RangeSetBuilder } from '@codemirror/state';
import {
  Decoration,
  type DecorationSet,
  EditorView,
  ViewPlugin,
  type ViewUpdate,
  drawSelection,
  keymap,
  lineNumbers,
} from '@codemirror/view';
import type { Problem } from 'fy-wasm';
import { useEffect, useEffectEvent, useRef } from 'react';

import { theme } from '../lib/theme';
import { tokenize } from '../lib/tokenize';

type Props = {
  label: string;
  numbers?: boolean;
  onChange: (source: string) => void;
  onRun?: () => void;
  problems: Problem[];
  source: string;
};

const decorate = (state: EditorState) => {
  const builder = new RangeSetBuilder<Decoration>();

  let start = 0;

  for (const { kind, text } of tokenize(state.doc.toString())) {
    const end = start + text.length;

    if (kind) {
      builder.add(start, end, Decoration.mark({ class: `tok-${kind}` }));
    }

    start = end;
  }

  return builder.finish();
};

const highlight = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;

    constructor(view: EditorView) {
      this.decorations = decorate(view.state);
    }

    update({ docChanged, state }: ViewUpdate) {
      if (docChanged) this.decorations = decorate(state);
    }
  },
  { decorations: ({ decorations }) => decorations }
);

const diagnostics = (problems: Problem[], length: number): Diagnostic[] =>
  problems
    .filter(({ line }) => line > 0)
    .map(({ end, message, start }) => ({
      from: Math.min(start, length),
      message,
      severity: 'error',
      to: Math.min(end, length),
    }));

export function Editor(props: Props) {
  const { label, numbers, problems, source } = props;

  const parent = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView>(null);

  const change = useEffectEvent((source: string) => props.onChange(source));
  const run = useEffectEvent(() => props.onRun?.());
  const initial = useEffectEvent(() => source);

  useEffect(() => {
    const editor = new EditorView({
      parent: parent.current!,
      state: EditorState.create({
        doc: initial(),
        extensions: [
          keymap.of([
            {
              key: 'Mod-Enter',
              run: () => {
                run();
                return true;
              },
            },
            indentWithTab,
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          history(),
          bracketMatching(),
          drawSelection(),
          highlight,
          theme,
          numbers ? lineNumbers() : [],
          EditorState.tabSize.of(2),
          EditorView.contentAttributes.of({ 'aria-label': label }),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) change(update.state.doc.toString());
          }),
        ],
      }),
    });

    view.current = editor;

    return () => editor.destroy();
  }, [label, numbers]);

  useEffect(() => {
    const editor = view.current!;

    if (editor.state.doc.toString() === source) return;

    editor.dispatch({
      changes: { from: 0, insert: source, to: editor.state.doc.length },
    });
  }, [source]);

  useEffect(() => {
    const editor = view.current!;

    editor.dispatch(
      setDiagnostics(
        editor.state,
        diagnostics(problems, editor.state.doc.length)
      )
    );
  }, [problems, source]);

  return <div ref={parent} className='h-full min-h-0 min-w-0' />;
}
