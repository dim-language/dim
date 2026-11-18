// @ts-check
import { readFileSync } from 'node:fs';
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import { ExpressiveCodeTheme } from '@astrojs/starlight/expressive-code';
import { darkTheme, lightTheme } from './src/code/themes.mjs';

const dimGrammar = JSON.parse(readFileSync(new URL('./src/code/dim.tmLanguage.json', import.meta.url), 'utf-8'));

// https://astro.build/config
export default defineConfig({
	integrations: [
		starlight({
			title: 'dim',
			description: 'dim (Diagram In Markup): bahasa untuk menulis arsitektur software sebagai satu peta yang bisa di-zoom.',
			logo: {
				light: './src/assets/logo-light.svg',
				dark: './src/assets/logo-dark.svg',
				// Dekoratif: judul "dim" tetap ditulis sebagai teks di sebelahnya.
				alt: '',
			},
			head: [{ tag: 'link', attrs: { rel: 'apple-touch-icon', href: '/apple-touch-icon.png' } }],
			locales: {
				root: { label: 'Bahasa Indonesia', lang: 'id' },
			},
			customCss: [
				'@fontsource/source-sans-3/400.css',
				'@fontsource/source-sans-3/400-italic.css',
				'@fontsource/source-sans-3/600.css',
				'@fontsource/source-serif-4/600.css',
				'@fontsource/ibm-plex-mono/400.css',
				'@fontsource/ibm-plex-mono/600.css',
				'./src/styles/theme.css',
			],
			expressiveCode: {
				themes: [ExpressiveCodeTheme.fromJSONString(JSON.stringify(darkTheme)), ExpressiveCodeTheme.fromJSONString(JSON.stringify(lightTheme))],
				useStarlightUiThemeColors: true,
				shiki: { langs: [dimGrammar] },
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
			},
			sidebar: [
				{
					label: 'Mulai',
					items: [{ slug: 'mulai/apa-itu-dim' }, { slug: 'mulai' }],
				},
				{
					label: 'Menulis model',
					items: [{ slug: 'menulis/elemen' }, { slug: 'menulis/relasi' }, { slug: 'menulis/memodelkan' }],
				},
				{
					label: 'Konsep',
					items: [
						{ slug: 'konsep/peta-zoom' },
						{ slug: 'konsep/aliran-data' },
						{ slug: 'konsep/level-kode' },
						{ slug: 'konsep/endpoint' },
						{ slug: 'konsep/alur' },
						{ slug: 'konsep/komposisi' },
						{ slug: 'konsep/rule' },
					],
				},
				{
					label: 'Referensi',
					items: [{ slug: 'referensi/spesifikasi' }, { slug: 'referensi/cli' }],
				},
			],
		}),
	],
});
