import assert from 'node:assert/strict';
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { Client } from '@modelcontextprotocol/sdk/client/index.js';
import { StdioClientTransport } from '@modelcontextprotocol/sdk/client/stdio.js';

const dir = mkdtempSync(join(tmpdir(), 'dim-mcp-'));
const entry = join(dir, 'main.dim');
const client = new Client({ name: 'dim-smoke', version: '1' });
try {
	cpSync('packages/sdk-typescript/test/fixtures/shop', dir, { recursive: true });
	await client.connect(new StdioClientTransport({
		command: resolve('target/debug/dim-mcp'), args: [entry],
	}));
	const { tools } = await client.listTools();
	assert.deepEqual(tools.map(t => t.name).sort(), [
		'dim_callers', 'dim_dependencies', 'dim_flows', 'dim_impact',
		'dim_inspect', 'dim_path', 'dim_search', 'dim_writers',
	]);
	const call = (name, id) => client.callTool({ name, arguments: { id } });
	const inspect = () => call('dim_inspect', 'customer');
	assert.match(JSON.stringify((await inspect()).structuredContent), /Shops online/);
	const impact = await call('dim_impact', 'shop.db');
	assert.match(JSON.stringify(impact.structuredContent), /checkout/);

	const original = readFileSync(entry, 'utf8');
	writeFileSync(entry, original.replace('Shops online', 'Saved edit'));
	assert.match(JSON.stringify((await inspect()).structuredContent), /Saved edit/);
	writeFileSync(entry, 'system broken {');
	const error = await inspect();
	assert.equal(error.isError, true);
	assert.match(error.content[0].text, /E006/);
	writeFileSync(entry, original);
	assert.match(JSON.stringify((await inspect()).structuredContent), /Shops online/);
	console.log('MCP discovery, inspection, impact, edits and recovery passed.');
} finally {
	await client.close();
	rmSync(dir, { recursive: true });
}
