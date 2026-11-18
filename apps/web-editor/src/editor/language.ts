// Tokenizer dim untuk highlight sintaks, mengikuti spesifikasi §3 (struktur leksikal) dan grammar
// TextMate docs (apps/docs/src/code/dim.tmLanguage.json). Hanya untuk warna; validasi tetap di compiler.

import { StreamLanguage, type StringStream } from '@codemirror/language';
import { tags as t } from '@lezer/highlight';

interface State {
	/** Sedang di dalam komentar blok atau string multi-baris yang belum ditutup. */
	inside: 'comment' | 'triple' | null;
	/** Token sebelumnya adalah jenis elemen, `flow`, atau `rule`: identifier berikutnya adalah nama yang didefinisikan. */
	defining: boolean;
}

const KINDS = new Set(['person', 'system', 'container', 'component', 'code']);
const KEYWORDS = new Set(['import', 'amends', 'extend', 'remove', 'this', 'forbid', 'require', 'allow']);
const ATTRIBUTES = new Set([
	'description',
	'tech',
	'tags',
	'shape',
	'external',
	'ui',
	'op',
	'data',
	'form',
	'visibility',
	'static',
	'abstract',
	'async',
	'type',
	'param',
	'returns',
	'throws',
	'step',
]);
const CONSTANTS = new Set([
	'use',
	'call',
	'read',
	'write',
	'publish',
	'subscribe',
	'extends',
	'implements',
	'owns',
	'refers',
	'push',
	'pull',
	'box',
	'person',
	'database',
	'queue',
	'browser',
	'mobile',
	'folder',
	'cylinder',
	'module',
	'class',
	'interface',
	'struct',
	'enum',
	'trait',
	'function',
	'method',
	'field',
	'public',
	'private',
	'protected',
	'internal',
]);

/** Isi string sampai penutup. Mengembalikan true kalau penutupnya ketemu. */
function readString(stream: StringStream, triple: boolean): boolean {
	while (!stream.eol()) {
		if (triple && stream.match('"""')) return true;
		const ch = stream.next();
		if (ch === '\\') stream.next();
		else if (!triple && ch === '"') return true;
	}
	return false;
}

/** Identifier yang diikuti `->`, `.`, atau `:` adalah bagian path atau id relasi, bukan atribut. */
const inPath = (stream: StringStream) => /^\s*(->|\.|:)/.test(stream.string.slice(stream.pos));

export const dimLanguage = StreamLanguage.define<State>({
	name: 'dim',
	startState: () => ({ inside: null, defining: false }),
	copyState: (s) => ({ ...s }),
	token(stream, state) {
		if (state.inside === 'comment') {
			if (stream.skipTo('*/')) {
				stream.match('*/');
				state.inside = null;
			} else stream.skipToEnd();
			return 'comment';
		}
		if (state.inside === 'triple') {
			if (readString(stream, true)) state.inside = null;
			return 'string';
		}
		if (stream.eatSpace()) return null;

		if (stream.match('//')) {
			stream.skipToEnd();
			return 'comment';
		}
		if (stream.match('/*')) {
			state.inside = 'comment';
			if (stream.skipTo('*/')) {
				stream.match('*/');
				state.inside = null;
			} else stream.skipToEnd();
			return 'comment';
		}
		if (stream.match('"""')) {
			state.defining = false;
			if (!readString(stream, true)) state.inside = 'triple';
			return 'string';
		}
		if (stream.eat('"')) {
			state.defining = false;
			readString(stream, false);
			return 'string';
		}
		if (stream.match('->')) return 'route';
		if (stream.match('::')) return 'route';
		if (stream.eat(/[{};.:]/)) {
			state.defining = false;
			return 'punctuation';
		}

		const word = stream.match(/^[A-Za-z_][A-Za-z0-9_]*/) as RegExpMatchArray | null;
		if (!word) {
			stream.next();
			return 'invalid';
		}
		const w = word[0];
		if (state.defining) {
			state.defining = false;
			return 'definition';
		}
		const path = inPath(stream);
		if (!path && (KINDS.has(w) || w === 'flow' || w === 'rule')) {
			state.defining = true;
			return 'kind';
		}
		if (/^\s*:(?!:)/.test(stream.string.slice(stream.pos))) return 'label';
		if (!path && KEYWORDS.has(w)) return 'keyword';
		if (!path && ATTRIBUTES.has(w)) return 'attribute';
		if (!path && CONSTANTS.has(w)) return 'constant';
		return 'path';
	},
	blankLine(state) {
		state.defining = false;
	},
	tokenTable: {
		kind: t.definitionKeyword,
		definition: t.definition(t.typeName),
		route: t.special(t.operator),
		label: t.labelName,
		attribute: t.propertyName,
		constant: t.atom,
		path: t.variableName,
	},
	languageData: {
		commentTokens: { line: '//', block: { open: '/*', close: '*/' } },
		closeBrackets: { brackets: ['{', '"'] },
	},
});
