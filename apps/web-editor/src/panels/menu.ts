// Menu popover: dibuka tombolnya lewat `popovertarget`, diletakkan di bawah tombol itu,
// bisa dijelajahi dengan tombol panah, dan menutup setelah satu butir dipilih.

export function setupMenu(button: HTMLButtonElement, menu: HTMLElement): void {
	const items = () => [...menu.querySelectorAll<HTMLElement>('.menu-item')].filter((el) => !el.hidden);

	button.setAttribute('aria-haspopup', 'menu');
	button.setAttribute('aria-expanded', 'false');

	menu.addEventListener('toggle', (ev) => {
		const open = (ev as ToggleEvent).newState === 'open';
		button.setAttribute('aria-expanded', String(open));
		if (!open) return;
		// Tepi kanan menu sejajar tepi kanan tombol, tapi tidak keluar dari jendela.
		const b = button.getBoundingClientRect();
		const w = menu.offsetWidth;
		const left = Math.max(8, Math.min(b.right - w, window.innerWidth - w - 8));
		menu.style.left = `${Math.round(left)}px`;
		menu.style.top = `${Math.round(b.bottom + 4)}px`;
		items()[0]?.focus();
	});

	menu.addEventListener('click', (ev) => {
		if ((ev.target as HTMLElement).closest('.menu-item')) menu.hidePopover();
	});

	menu.addEventListener('keydown', (ev) => {
		const list = items();
		const at = list.indexOf(document.activeElement as HTMLElement);
		let next: number;
		if (ev.key === 'ArrowDown') next = (at + 1) % list.length;
		else if (ev.key === 'ArrowUp') next = (at - 1 + list.length) % list.length;
		else if (ev.key === 'Home') next = 0;
		else if (ev.key === 'End') next = list.length - 1;
		else return;
		ev.preventDefault();
		list[next]?.focus();
	});
}
