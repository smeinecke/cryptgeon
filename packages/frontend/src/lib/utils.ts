import { t } from 'svelte-intl-precompile'
import { get } from 'svelte/store'

import { notify } from './toast'

export async function copy(value: string) {
	const msg = get(t)('common.copied_to_clipboard')
	try {
		// navigator.clipboard requires a secure context - fall back for http deployments
		if (window.navigator.clipboard?.writeText) {
			await window.navigator.clipboard.writeText(value)
		} else if (!legacyCopy(value)) {
			throw new Error('legacy copy failed')
		}
		notify.success(msg)
	} catch {
		try {
			if (legacyCopy(value)) {
				notify.success(msg)
			}
		} catch {
			// neither method available - nothing was copied, stay silent
		}
	}
}

function legacyCopy(value: string): boolean {
	const el = document.createElement('textarea')
	el.value = value
	el.style.position = 'fixed'
	el.style.opacity = '0'
	document.body.appendChild(el)
	el.select()
	const ok = document.execCommand('copy')
	el.remove()
	return ok
}

export function getCSSVariable(variable: string): string {
	if (typeof window === 'undefined') return ''
	return window.getComputedStyle(window.document.body).getPropertyValue(variable)
}
