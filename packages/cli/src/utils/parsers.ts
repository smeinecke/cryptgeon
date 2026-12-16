import { InvalidArgumentError, InvalidOptionArgumentError } from '@commander-js/extra-typings'
import { accessSync, constants, statSync } from 'node:fs'
import { resolve } from 'node:path'

export function parseFile(value: string, before: string[] = []) {
  try {
    const file = resolve(value)
    accessSync(file, constants.R_OK)
    // Directories pass the access check but fail with a cryptic error when
    // read during the upload.
    if (!statSync(file).isFile()) throw new InvalidArgumentError('not a file')
    return [...before, file]
  } catch (e) {
    if (e instanceof InvalidArgumentError) throw e
    throw new InvalidArgumentError('cannot access file')
  }
}

export function parseURL(value: string, _: URL): URL {
  try {
    return new URL(value)
  } catch {
    throw new InvalidArgumentError('is not a valid url')
  }
}

export function parseNumber(value: string, _: number): number {
  const n = Number.parseInt(value, 10)
  if (Number.isNaN(n)) throw new InvalidOptionArgumentError('invalid number')
  return n
}
