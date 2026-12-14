// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

// https://astro.build/config
export default defineConfig({
	integrations: [
		starlight({
			title: 'dim',
			description: 'dim (Diagram In Markup): a language for writing software architecture as one zoomable map.',
			social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/dim-language/dim' }],
			head: [{ tag: 'link', attrs: { rel: 'apple-touch-icon', href: '/apple-touch-icon.png' } }],
			locales: {
				root: { label: 'English', lang: 'en' },
				id: { label: 'Bahasa Indonesia', lang: 'id' },
			},
			customCss: [
				'@fontsource/poppins/300.css',
				'@fontsource-variable/inter/wght.css',
				'@fontsource-variable/inter/wght-italic.css',
				'@fontsource/poppins/600.css',
				'@fontsource/poppins/700.css',
				'@fontsource/ibm-plex-mono/400.css',
				'@fontsource/ibm-plex-mono/600.css',
				'./src/styles/theme.css',
			],
			components: {
				Header: './src/components/Header.astro',
				PageTitle: './src/components/PageTitle.astro',
			},
			sidebar: [
				{
					label: 'Get Started', translations: { id: 'Mulai' },
					items: [{ slug: 'mulai/apa-itu-dim' }, { slug: 'ekosistem' }],
				},
				{
					label: 'Handbook', translations: { id: 'Buku Panduan' },
					items: [
						{ slug: 'panduan' }, { slug: 'menulis/memodelkan' }, { slug: 'menulis/konfigurasi' },
						{ slug: 'menulis/elemen' }, { slug: 'menulis/relasi' }, { slug: 'konsep/aliran-data' },
						{ slug: 'konsep/endpoint' }, { slug: 'konsep/level-kode' }, { slug: 'konsep/alur' },
						{ slug: 'konsep/komposisi' }, { slug: 'konsep/deployment' }, { slug: 'konsep/peta-zoom' },
					],
				},
				{
					label: 'Reference', translations: { id: 'Referensi' },
					items: [
						{ slug: 'referensi' }, { slug: 'referensi/cli' }, { slug: 'referensi/baris-perintah' },
						{
							label: 'Language specification',
							translations: { id: 'Spesifikasi bahasa' },
							collapsed: true,
							items: [
								{ slug: 'referensi/spesifikasi', label: 'Overview', translations: { id: 'Ikhtisar' } },
								{ slug: 'referensi/spesifikasi/sintaks' },
								{ slug: 'referensi/spesifikasi/konfigurasi' },
								{ slug: 'referensi/spesifikasi/model' },
								{ slug: 'referensi/spesifikasi/level-kode' },
								{ slug: 'referensi/spesifikasi/tipe' },
								{ slug: 'referensi/spesifikasi/relasi' },
								{ slug: 'referensi/spesifikasi/endpoint' },
								{ slug: 'referensi/spesifikasi/komposisi-dan-flow' },
								{ slug: 'referensi/spesifikasi/deployment' },
								{ slug: 'referensi/spesifikasi/semantik-zoom' },
								{ slug: 'referensi/spesifikasi/validasi' },
								{ slug: 'referensi/spesifikasi/output' },
								{ slug: 'referensi/spesifikasi/bentuk-kanonik' },
							],
						},
					],
				},
				{
					label: 'Tutorials', translations: { id: 'Tutorial' },
					items: [
						{ slug: 'mulai' }, { slug: 'mulai/checkout' },
						{ slug: 'mulai/kontrak' }, { slug: 'mulai/review' },
						{ slug: 'ekosistem/peta-web' },
					],
				},
			],
		}),
	],
});
