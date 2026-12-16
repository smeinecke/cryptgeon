import { access, constants, writeFile } from 'node:fs/promises'
import { basename, resolve, win32 } from 'node:path'

// Last path segment only. win32.basename also treats "\" as a separator.
export function safeDownloadName(name: string): string {
	if (typeof name !== 'string') throw new Error('Invalid file name')
	const base = win32.basename(basename(name))
	if (base === '' || base === '.' || base === '..') throw new Error('Invalid file name')
	return base
}

export async function saveDownloadedFile(name: string, data: Uint8Array, directory = process.cwd()) {
	const safe = safeDownloadName(name)
	let filename = resolve(directory, safe)
	// The exists-check-then-write pattern is only safe because callers save
	// sequentially; concurrent use would race.
	for (let attempt = 0; ; attempt++) {
		try {
			await access(filename, constants.R_OK)
			const prefix = attempt === 0 ? `${Date.now()}` : `${Date.now()}-${attempt}`
			filename = resolve(directory, `${prefix}-${safe}`)
		} catch {
			break
		}
	}
	await writeFile(filename, data)
	console.log(`Saved: ${basename(filename)}`)
	return filename
}
