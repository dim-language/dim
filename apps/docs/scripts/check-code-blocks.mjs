// Validate the generated site including cached HTML, before deployment.
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';

const dist = new URL('../dist/', import.meta.url);
for (const path of readdirSync(dist, { recursive: true })) {
	if (!path.endsWith('.html')) continue;
	const html = readFileSync(new URL(path, dist), 'utf8');
	for (const [, asset] of html.matchAll(/(?:src|href)="\/(_astro\/ec\.[^"]+\.(?:css|js))"/g)) {
		assert(existsSync(new URL(asset, dist)), `${path} references missing ${asset}`);
	}
}
for (const route of ['mulai/checkout', 'id/mulai/checkout', 'mulai/review', 'referensi/spesifikasi/relasi']) {
	const html = readFileSync(new URL(route + '/index.html', dist), 'utf8');
	const code = language => html.split(`<pre data-language="${language}"`)[1]?.split('</code>')[0] ?? '';
	assert.match(code('dim'), /<span style="--0:/, route);
	if (route.endsWith('checkout')) {
		assert(html.includes('Postgres'), route);
		assert(code('text').split('<code>')[1]?.replace(/<[^>]*>/g, '').trim(), route);
	}
	if (route.endsWith('review')) assert.equal(html.match(/class="ec-line highlight ins"/g)?.length, 6);
}
