// Tema CodeMirror. Warna token ada di styles/tokens.css sebagai --code-*, jadi satu tema ini
// mengikuti mode terang dan gelap tanpa membuat ulang editor. Latar editor transparan:
// permukaannya adalah kaca panel kode.

import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { EditorView } from '@codemirror/view';
import { tags as t } from '@lezer/highlight';

const editorTheme = EditorView.theme({
	'&': {
		height: '100%',
		color: 'var(--code-fg)',
		backgroundColor: 'transparent',
		fontSize: '12px',
	},
	'.cm-scroller': {
		fontFamily: 'var(--font-mono)',
		lineHeight: '20px',
	},
	'.cm-content': { caretColor: 'var(--ink)', padding: '12px 0' },
	'.cm-line': { padding: '0 16px 0 0' },
	'.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--ink)', borderLeftWidth: '2px' },
	'&.cm-focused': { outline: 'none' },
	'&.cm-focused .cm-selectionBackground, .cm-selectionBackground, ::selection': {
		backgroundColor: 'var(--code-selection)',
	},
	// Nomor baris rata kanan di x 40, kode mulai di x 48: kolom nomor berada di dalam margin 16px panel.
	'.cm-gutters': {
		backgroundColor: 'transparent',
		color: 'var(--code-muted)',
		border: '0',
	},
	'.cm-lineNumbers .cm-gutterElement': { minWidth: '40px', padding: '0 0 0 16px' },
	'.cm-lineNumbers': { marginRight: '8px' },
	// Baris kursor hanya disorot selama editor memegang fokus, jadi sorotan itu juga penanda fokus.
	'.cm-activeLine': { backgroundColor: 'transparent' },
	'&.cm-focused .cm-activeLine': { backgroundColor: 'var(--code-line)' },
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
		border: '0',
		borderRadius: '8px',
		backgroundColor: 'var(--surface)',
		color: 'var(--text)',
		boxShadow: 'var(--shadow-panel)',
		overflow: 'hidden',
	},
	'.cm-diagnostic': { padding: '8px 12px', fontFamily: 'var(--font)', fontSize: '12px', lineHeight: '16px', borderLeft: '0' },
	'.cm-diagnostic-error, .cm-diagnostic-warning': { borderLeft: '0' },
	'.cm-diagnostic-error::before': { content: '"Error: "', fontWeight: '600', color: 'var(--error)' },
	'.cm-diagnostic-warning::before': { content: '"Peringatan: "', fontWeight: '600', color: 'var(--ink)' },
});

const highlight = HighlightStyle.define([
	{ tag: t.comment, color: 'var(--code-muted)' },
	{ tag: t.string, color: 'var(--code-string)' },
	{ tag: t.escape, color: 'var(--code-kind)' },
	{ tag: [t.definitionKeyword, t.keyword], color: 'var(--code-kind)', fontWeight: '600' },
	{ tag: t.special(t.operator), color: 'var(--code-route)', fontWeight: '600' },
	{ tag: t.punctuation, color: 'var(--code-fg)' },
	{ tag: t.definition(t.typeName), color: 'var(--code-strong)', fontWeight: '600' },
	{ tag: t.labelName, color: 'var(--code-route)' },
	{ tag: t.atom, color: 'var(--code-constant)' },
	{ tag: t.propertyName, color: 'var(--code-property)' },
	{ tag: t.variableName, color: 'var(--code-fg)' },
	{ tag: t.invalid, color: 'var(--code-route)', textDecoration: 'underline' },
]);

export const dimTheme = [editorTheme, syntaxHighlighting(highlight)];
