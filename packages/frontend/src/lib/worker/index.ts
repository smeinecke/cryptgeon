import { wrap, type Remote } from 'comlink'

import CryptWorker from './worker?worker'
import type { packContent, unpackContent, NoteContent } from '@cryptgeon/shared'

export type WorkerHandle = {
	api: Remote<WorkerConract>
	terminate: () => void
}

export function createWorker(): WorkerHandle {
	const worker = new CryptWorker()
	return { api: wrap<WorkerConract>(worker), terminate: () => worker.terminate() }
}

// unpackContent decompresses attacker-controlled data (lz4js hangs forever on
// some malformed frames), so decryption must be interruptible. The timeout
// kills the worker thread and surfaces as a decryption failure instead of a
// frozen tab.
export async function unpackWithTimeout(
	data: Uint8Array,
	key: Uint8Array,
	extra: Uint8Array | undefined,
	timeoutMs = 10_000
): Promise<NoteContent> {
	const handle = createWorker()
	try {
		return await Promise.race([
			handle.api.unpack(data, key, extra),
			new Promise<never>((_, reject) =>
				setTimeout(() => reject(new Error('decryption timed out')), timeoutMs)
			),
		])
	} finally {
		handle.terminate()
	}
}

export type WorkerConract = {
	pack: typeof packContent
	unpack: typeof unpackContent
}
