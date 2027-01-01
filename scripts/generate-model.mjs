// Generate TypeScript for the subset of JSON Schema emitted by dim-core.
// Serde omits None in the compiled output, so absence is represented by ?.
import { readFile, writeFile } from 'node:fs/promises';

const input = new URL('../crates/dim-core/model.schema.json', import.meta.url);
const output = new URL('../packages/sdk-typescript/src/model.generated.ts', import.meta.url);
const schema = JSON.parse(await readFile(input, 'utf8'));
const literal = (v) => JSON.stringify(v);

function type(s) {
	if ('const' in s) return literal(s.const);
	if (s.enum) return s.enum.map(literal).join(' | ');
	const parts = [];
	if (s.$ref) {
		const key = s.$ref.split('/').at(-1);
		if (!Object.hasOwn(schema.$defs, key)) throw new Error('Unknown reference ' + s.$ref);
		parts.push('Schema' + key);
	}
	// A tagged variant has both a $ref and inline properties. A flattened
	// enum can also have shared fields alongside its union of variants.
	if (s.properties) {
		const fields = Object.entries(s.properties).map(([key, value]) => {
			const doc = value.description ? '/** ' + value.description.replaceAll('*/', '* /') + ' */\n\t' : '';
			const name = /^[$\w]+$/.test(key) ? key : literal(key);
			return doc + name + (s.required?.includes(key) ? '' : '?') + ': ' + type(value) + ';';
		});
		parts.push('{\n\t' + fields.join('\n\t') + '\n}');
	}
	const variants = s.oneOf ?? s.anyOf;
	if (variants) {
		const choices = variants.filter((v) => v.type !== 'null').map(type);
		if (!choices.length) throw new Error('Empty union');
		parts.push(choices.length === 1 ? choices[0] : '(\n\t| ' + choices.join('\n\t| ') + '\n)');
	}
	if (parts.length) return parts.join(' & ');
	const kinds = [s.type].flat().filter((t) => t !== 'null');
	if (kinds.length !== 1) throw new Error('Unsupported type ' + literal(s));
	switch (kinds[0]) {
		case 'array': return 'Array<' + type(s.items) + '>';
		case 'object':
			if (s.additionalProperties === true) return 'Record<string, unknown>';
			return s.additionalProperties ? 'Record<string, ' + type(s.additionalProperties) + '>' : 'object';
		case 'integer': case 'number': return 'number';
		case 'boolean': case 'string': return kinds[0];
		default: throw new Error('Unsupported schema ' + literal(s));
	}
}

const declarations = Object.entries({ ...schema.$defs, Model: schema })
	.map(([key, value]) => 'export type Schema' + key + ' = ' + type(value) + ';');
const code = '// Generated from dim-core/model.schema.json by scripts/generate-model.mjs.\n\n' + declarations.join('\n\n') + '\n';
if (process.argv.includes('--check')) {
	if (await readFile(output, 'utf8') !== code) throw new Error('Stale model types. Run bun scripts/generate-model.mjs');
} else {
	await writeFile(output, code);
}
