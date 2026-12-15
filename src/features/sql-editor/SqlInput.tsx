import { defaultKeymap, history, historyKeymap } from "@codemirror/commands";
import { MSSQL, MySQL, PostgreSQL, SQLite, sql } from "@codemirror/lang-sql";
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { Compartment, EditorState } from "@codemirror/state";
import {
  EditorView,
  drawSelection,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
  placeholder,
} from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { useEffect, useRef } from "react";
import type { Engine } from "../database/types";

const dialects = {
  postgresql: PostgreSQL,
  mysql: MySQL,
  mariadb: MySQL,
  sqlite: SQLite,
  sqlserver: MSSQL,
};
const highlight = HighlightStyle.define([
  { tag: [tags.keyword, tags.operatorKeyword], class: "text-violet-500" },
  { tag: [tags.number, tags.bool, tags.null], class: "text-workspace-warning" },
  {
    tag: [tags.string, tags.special(tags.string)],
    class: "text-workspace-emerald",
  },
  { tag: tags.comment, class: "text-workspace-muted italic" },
]);

export function SqlInput({
  value,
  engine,
  onChange,
  onRun,
  viewRef,
}: {
  value: string;
  engine?: Engine;
  onChange: (value: string) => void;
  onRun: () => void;
  viewRef: React.RefObject<EditorView | null>;
}) {
  const host = useRef<HTMLDivElement>(null);
  const dialect = useRef(new Compartment());
  const callbacks = useRef({ onChange, onRun });
  callbacks.current = { onChange, onRun };
  const initialValue = useRef(value);

  useEffect(() => {
    if (!host.current) return;
    const editor = new EditorView({
      parent: host.current,
      state: EditorState.create({
        doc: initialValue.current,
        extensions: [
          lineNumbers(),
          highlightActiveLineGutter(),
          drawSelection(),
          history(),
          dialect.current.of(sql()),
          syntaxHighlighting(highlight),
          placeholder("Enter a SQL statement…"),
          EditorView.contentAttributes.of({
            "aria-label": "SQL statement",
            spellcheck: "false",
          }),
          keymap.of([
            {
              key: "Mod-Enter",
              run: () => {
                callbacks.current.onRun();
                return true;
              },
            },
            ...defaultKeymap,
            ...historyKeymap,
          ]),
          EditorView.updateListener.of((update) => {
            if (update.docChanged)
              callbacks.current.onChange(update.state.doc.toString());
          }),
        ],
      }),
    });
    viewRef.current = editor;
    return () => {
      editor.destroy();
      viewRef.current = null;
    };
  }, [viewRef]);

  useEffect(() => {
    viewRef.current?.dispatch({
      effects: dialect.current.reconfigure(
        sql({ dialect: engine ? dialects[engine] : undefined }),
      ),
    });
  }, [engine, viewRef]);

  return (
    <div
      ref={host}
      className="flex min-h-48 grow flex-col overflow-hidden rounded-xl border border-workspace-border bg-workspace-background focus-within:border-workspace-emerald/60 [&_.cm-editor]:min-h-48 [&_.cm-editor]:flex-1 [&_.cm-editor]:text-sm [&_.cm-editor.cm-focused]:outline-none [&_.cm-scroller]:max-h-[48dvh] [&_.cm-scroller]:flex-1 [&_.cm-content]:px-3 [&_.cm-content]:py-3 [&_.cm-gutters]:!border-workspace-border [&_.cm-gutters]:!bg-workspace-panel [&_.cm-gutters]:!text-workspace-muted [&_.cm-activeLineGutter]:!bg-workspace-elevated [&_.cm-lineNumbers_.cm-gutterElement]:!px-4 [&_.cm-cursor]:!border-workspace-text [&_.cm-selectionBackground]:!bg-workspace-emerald/25 [&_.cm-placeholder]:!text-workspace-muted"
    />
  );
}
