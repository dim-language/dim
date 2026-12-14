// @ts-check
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { defineEcConfig, ExpressiveCodeTheme } from '@astrojs/starlight/expressive-code';
import { darkTheme, lightTheme } from './src/code/themes.mjs';

// Grammar dim untuk Shiki. Daftar katanya (`{{kinds}}`, `{{attributes}}`, …) diisi dari kosakata compiler,
// yang dirilis bersama runtime SDK.
const vocab = JSON.parse(readFileSync(createRequire(import.meta.url).resolve('@dim/sdk/vocab.json'), 'utf-8'));
// Keyword yang sudah punya pola sendiri di grammar, atau yang juga atribut (`tech`), tidak ikut `statements`.
const ownPattern = ['dim', 'import', 'amends', 'extend', 'remove', 'unset', 'flow'];
const words = {
	kinds: vocab.kinds,
	statements: vocab.statementKeywords.filter(
		(/** @type {string} */ w) => !ownPattern.includes(w) && !vocab.attributes.includes(w),
	),
	attributes: vocab.attributes,
	types: vocab.types,
	// `none` dan `cookie` (skema auth) dibiarkan polos; `cookie` sudah berwarna sebagai atribut endpoint.
	values: vocab.values.filter((/** @type {string} */ w) => w !== 'none' && w !== 'cookie'),
};
const grammarText = readFileSync(new URL('./src/code/dim.tmLanguage.json', import.meta.url), 'utf-8');
const dimGrammar = JSON.parse(grammarText, (key, value) =>
	typeof value === 'string' && key !== 'comment'
		? value.replace(/\{\{(\w+)\}\}/g, (_, name) => {
				const list = words[/** @type {keyof typeof words} */ (name)];
				if (!list) throw new Error(`dim.tmLanguage.json: daftar {{${name}}} tidak dikenal`);
				return list.join('|');
			})
		: value,
);
const tutorialDir = new URL('./src/examples/model-pertama/', import.meta.url);

export default defineEcConfig({
	themes: [ExpressiveCodeTheme.fromJSONString(JSON.stringify(darkTheme)), ExpressiveCodeTheme.fromJSONString(JSON.stringify(lightTheme))],
	useStarlightUiThemeColors: true,
	shiki: { langs: [dimGrammar] },
	plugins: [{
		name: 'Contoh tutorial dim',
		hooks: {
			preprocessCode({ codeBlock }) {
				const example = codeBlock.metaOptions.getString('contoh-tutorial');
				if (!example) return;

				const source = (/^[a-z-]+\.(dim|mjs)$/.test(example) || example === 'ShopMap.astro' || example === 'dim.config')
					? readFileSync(new URL(example, tutorialDir), 'utf8')
					: JSON.parse(readFileSync(new URL('cek.json', tutorialDir), 'utf8'))[example];
				if (typeof source !== 'string') throw new Error(`Contoh tutorial tidak ditemukan: ${example}`);

				const existing = codeBlock.getLines();
				if (existing.length) codeBlock.deleteLines(existing.map((_, index) => index));
				codeBlock.insertLines(0, source.trimEnd().split(/\r?\n/));
			},
		},
	}],
	styleOverrides: {
		borderRadius: '4px',
		codeFontFamily: "'IBM Plex Mono', ui-monospace, monospace",
	},
	defaultProps: {
		// Baris panjang dibungkus supaya kode tidak perlu digeser di layar sempit.
		wrap: true,
		// Perintah shell ditampilkan tanpa bingkai jendela terminal.
		overridesByLang: { 'bash,sh,shell': { frame: 'none' } },
	},
});
