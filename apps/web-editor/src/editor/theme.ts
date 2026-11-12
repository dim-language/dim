// Tema CodeMirror "kertas peta" / "peta malam". Warna token sama dengan blok kode docs
// (apps/docs/src/code/themes.mjs); nilainya ada di styles/tokens.css sebagai --code-*, jadi satu
// tema ini mengikuti mode terang dan gelap tanpa membuat ulang editor.

import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { EditorView } from '@codemirror/view';
import { tags as t } from '@lezer/highlight';

const editorTheme = EditorView.theme({
	'&': {
		height: '100%',
		color: 'var(--code-fg)',
		backgroundColor: 'var(--code-bg)',
		fontSize: '0.875rem',
	},
	'.cm-scroller': {
		fontFamily: "'IBM Plex Mono', ui-monospace, monospace",
		lineHeight: '1.6',
	},
	'.cm-content': { caretColor: 'var(--ink)', padding: '0.5rem 0' },
	'.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--ink)', borderLeftWidth: '2px' },
	'&.cm-focused': { outline: 'none' },
	'&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': {
		backgroundColor: 'var(--code-selection)',
	},
	'.cm-gutters': {
		backgroundColor: 'var(--code-bg)',
		color: 'var(--muted)',
		borderRight: '1px solid var(--rule)',
	},
	'.cm-activeLine': { backgroundColor: 'transparent' },
	'.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--ink)' },
	'.cm-matchingBracket': { outline: '1px solid var(--muted)', backgroundColor: 'transparent' },
	// Error dan warning dibedakan bentuk garis bawahnya, bukan hanya warnanya.
	'.cm-lintRange-error': {
		backgroundImage: 'none',
		textDecoration: 'underline wavy var(--error)',
		textDecorationThickness: '1.5px',
		textUnderlineOffset: '3px',
	},
	'.cm-lintRange-warning': {
		backgroundImage: 'none',
		textDecoration: 'underline dashed var(--muted)',
		textDecorationThickness: '1.5px',
		textUnderlineOffset: '3px',
	},
	'.cm-tooltip': {
		border: '1.5px solid var(--ink)',
		borderRadius: '2px',
		backgroundColor: 'var(--surface)',
		color: 'var(--text)',
	},
	'.cm-diagnostic': { padding: '0.35rem 0.6rem', fontFamily: "'Source Sans 3', sans-serif", borderLeft: '0' },
	'.cm-diagnostic-error, .cm-diagnostic-warning': { borderLeft: '0' },
	'.cm-diagnostic-error::before': { content: '"Error: "', fontWeight: '600', color: 'var(--error)' },
	'.cm-diagnostic-warning::before': { content: '"Peringatan: "', fontWeight: '600', color: 'var(--ink)' },
});

const highlight = HighlightStyle.define([
	{ tag: t.comment, color: 'var(--code-muted)', fontStyle: 'italic' },
	{ tag: t.string, color: 'var(--code-string)' },
	{ tag: t.escape, color: 'var(--code-kind)' },
	{ tag: [t.definitionKeyword, t.keyword], color: 'var(--code-kind)', fontWeight: '700' },
	{ tag: t.special(t.operator), color: 'var(--code-route)', fontWeight: '700' },
	{ tag: t.punctuation, color: 'var(--code-muted)' },
	{ tag: t.definition(t.typeName), color: 'var(--code-strong)', fontWeight: '700' },
	{ tag: t.labelName, color: 'var(--code-route)' },
	{ tag: t.atom, color: 'var(--code-constant)' },
	{ tag: t.propertyName, color: 'var(--code-property)' },
	{ tag: t.variableName, color: 'var(--code-fg)' },
	{ tag: t.invalid, color: 'var(--code-route)', textDecoration: 'underline' },
]);

export const dimTheme = [editorTheme, syntaxHighlighting(highlight)];
