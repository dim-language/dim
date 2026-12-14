/** @param {'light' | 'dark'} type */
function theme(type) {
	const c =
		type === 'light'
			? {
					bg: '#f6f7f9',
					fg: '#343e4d',
					muted: '#5f6a6b',
					strong: '#161b24',
					kind: '#1f4e66',
					string: '#6b4a12',
					constant: '#3d5c2e',
					property: '#4a3f6b',
					route: '#7A501F',
					selection: '#f4e2b8',
				}
			: {
					bg: '#1c2330',
					fg: '#d4d8df',
					muted: '#a9b2c0',
					strong: '#fafafa',
					kind: '#8fc1d6',
					string: '#d9c08a',
					constant: '#a9c99a',
					property: '#c3b6e6',
					route: '#e6bf73',
					selection: '#394250',
				};

	return {
		name: type === 'light' ? 'dim-light' : 'dim-dark',
		type,
		colors: {
			'editor.background': c.bg,
			'editor.foreground': c.fg,
			'editor.selectionBackground': c.selection,
		},
		tokenColors: [
			{ scope: ['comment', 'punctuation.definition.comment'], settings: { foreground: c.muted, fontStyle: 'italic' } },
			{ scope: ['string', 'markup.inline.raw'], settings: { foreground: c.string } },
			{ scope: ['constant.character.escape'], settings: { foreground: c.kind } },
			{
				scope: ['keyword', 'storage', 'storage.type', 'keyword.control'],
				settings: { foreground: c.kind, fontStyle: 'bold' },
			},
			{ scope: ['keyword.operator.arrow.dim', 'keyword.operator.root.dim'], settings: { foreground: c.route, fontStyle: 'bold' } },
			{ scope: ['keyword.operator', 'punctuation'], settings: { foreground: c.muted } },
			{
				scope: ['entity.name', 'entity.name.type', 'entity.name.function', 'support.function'],
				settings: { foreground: c.strong, fontStyle: 'bold' },
			},
			{ scope: ['entity.name.label'], settings: { foreground: c.route } },
			{ scope: ['constant', 'constant.numeric', 'constant.language', 'support.constant'], settings: { foreground: c.constant } },
			{ scope: ['variable.other.property', 'support.type.property-name', 'meta.object-literal.key'], settings: { foreground: c.property } },
			{ scope: ['variable', 'variable.other.path.dim'], settings: { foreground: c.fg } },
			{ scope: ['invalid'], settings: { foreground: c.route, fontStyle: 'underline' } },
		],
	};
}

export const lightTheme = theme('light');
export const darkTheme = theme('dark');
