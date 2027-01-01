// @ts-check
import { readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import { resolve } from 'node:path';
import { createRequire } from 'node:module';
import { defineEcConfig, ExpressiveCodeBlock, ExpressiveCodeTheme } from '@astrojs/starlight/expressive-code';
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
// Astro bundles this module into a prerender chunk. Resolve source assets
// from the docs package, which is the working directory of the build scripts.
const sourceDir = pathToFileURL(resolve('src') + '/');
const grammarText = readFileSync(new URL('code/dim.tmLanguage.json', sourceDir), 'utf-8');
const dimGrammar = JSON.parse(grammarText, (key, value) =>
	typeof value === 'string' && key !== 'comment'
		? value.replace(/\{\{(\w+)\}\}/g, (_, name) => {
				const list = words[/** @type {keyof typeof words} */ (name)];
				if (!list) throw new Error(`dim.tmLanguage.json: daftar {{${name}}} tidak dikenal`);
				return list.join('|');
			})
		: value,
);
const tutorialDir = new URL('examples/model-pertama/', sourceDir);

export default defineEcConfig({
	themes: [ExpressiveCodeTheme.fromJSONString(JSON.stringify(darkTheme)), ExpressiveCodeTheme.fromJSONString(JSON.stringify(lightTheme))],
	useStarlightUiThemeColors: true,
	shiki: { langs: [dimGrammar] },
	// Populate the block before marker ranges are resolved.
	customCreateBlock({ input }) {
		const block = new ExpressiveCodeBlock(input);
		const example = block.metaOptions.getString('contoh-tutorial');
		if (!example) return block;
		const source = (/^[a-z-]+\.(dim|mjs)$/.test(example) || example === 'ShopMap.astro' || example === 'dim.config')
			? readFileSync(new URL(example, tutorialDir), 'utf8')
			: JSON.parse(readFileSync(new URL('cek.json', tutorialDir), 'utf8'))[example];
		if (typeof source !== 'string') throw new Error(`Contoh tutorial tidak ditemukan: ${example}`);
		return new ExpressiveCodeBlock({ ...input, code: source.trimEnd() });
	},
	styleOverrides: {
		borderRadius: '6px',
		codeLineHeight: '1.5',
		codePaddingBlock: 'var(--dim-code-pad, 16px)',
		codePaddingInline: 'var(--dim-code-pad, 16px)',
		frames: { frameBoxShadowCssValue: 'none' },
		codeFontFamily: "'IBM Plex Mono', ui-monospace, monospace",
	},
	defaultProps: {
		// Baris panjang dibungkus supaya kode tidak perlu digeser di layar sempit.
		wrap: true,
		// Perintah shell ditampilkan tanpa bingkai jendela terminal.
		overridesByLang: { 'bash,sh,shell': { frame: 'none' } },
	},
});
