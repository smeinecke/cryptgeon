import inquirer from 'inquirer'
import { decode } from '@msgpack/msgpack'
import pretty from 'pretty-bytes'
import { deriveKey, setServer, info, get, unpackContent } from '@cryptgeon/shared'

import { saveDownloadedFile } from '../utils/filename.js'

export async function download(url: URL, all: boolean, suggestedPassword?: string) {
  setServer(url.origin)
  const id = url.pathname.split('/')[2]
  if (!id) throw new Error('Invalid URL')
  const meta = await info(id)
  if (!meta) throw new Error('Note does not exist or is expired')

  const passwordProtected = !!(meta.extra && meta.extra.length > 0)
  // A crafted note can carry arbitrary bytes in extra; malformed salt
  // payloads must surface as a clean error instead of an uncaught throw.
  let salt: Uint8Array | null = null
  if (passwordProtected) {
    try {
      salt = new Uint8Array((decode(meta.extra!) as any).salt)
    } catch {
      throw new Error('Note is corrupted')
    }
  }

  // Resolve the first password before consuming the note, so aborting the
  // prompt leaves the note untouched.
  let password: string | undefined
  if (passwordProtected) {
    password = suggestedPassword
    if (!password) {
      const response = await inquirer.prompt([
        { type: 'password', message: 'Note password', name: 'password' },
      ])
      password = response.password
    }
  }

  const note = await get(id)
  if (!note) throw new Error('Could not load note')

  // Decryption is retried locally: fetching the note consumes a view, so a
  // mistyped password must not force another download.
  const maxAttempts = passwordProtected ? 3 : 1
  let content: ReturnType<typeof unpackContent> | null = null
  let lastError: unknown = null
  for (let attempt = 1; attempt <= maxAttempts && !content; attempt++) {
    let key: Uint8Array
    if (passwordProtected) {
      if (attempt > 1) {
        const response = await inquirer.prompt([
          { type: 'password', message: 'Note password', name: 'password' },
        ])
        password = response.password
      }
      key = deriveKey(password!, salt!)
    } else {
      const hex = url.hash.slice(1)
      key = new Uint8Array(Buffer.from(hex, 'hex'))
    }
    try {
      content = unpackContent(note.data, key, meta.extra)
    } catch (e) {
      lastError = e
      if (attempt < maxAttempts) console.error('Decryption failed, try again.')
    }
  }
  if (!content) throw lastError instanceof Error ? lastError : new Error('Decryption failed')

  switch (content.type) {
    case 'files':
      const files: { name: string; data: Uint8Array }[] = content.data
      let selected: typeof files
      if (all) {
        selected = files
      } else {
        const { names } = await inquirer.prompt([
          {
            type: 'checkbox',
            message: 'What files should be saved?',
            name: 'names',
            choices: files.map((f) => ({
              value: f.name,
              name: `${f.name} - ${pretty(f.data.length, { binary: true })}`,
              checked: true,
            })),
          },
        ])
        selected = files.filter((f) => names.includes(f.name))
      }
      if (!selected.length) throw new Error('No files selected')
      // Sequential on purpose: concurrent saves race on the exists-check and
      // same-named files would overwrite each other.
      for (const f of selected) await saveDownloadedFile(f.name, f.data)
      break
    case 'text':
      console.log(content.data)
      break
    default:
      throw new Error('Unknown content type')
  }
}