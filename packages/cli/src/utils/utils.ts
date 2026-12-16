import { exit as exitNode } from 'node:process'
import { status, type Status } from '@cryptgeon/shared'

export function exit(message: string): never {
  console.error(message)
  exitNode(1)
}

export async function checkConstrains(constrains: { views?: number; minutes?: number }): Promise<Status> {
  // Validate before defaulting: an explicit 0 must be rejected, not silently
  // corrected to the default (the falsy check cannot tell them apart).
  if (constrains.views !== undefined && constrains.views < 1) exit('views must be at least 1')
  if (constrains.minutes !== undefined && constrains.minutes < 1) exit('minutes must be at least 1')

  if (!constrains.views && !constrains.minutes) constrains.views = 1

  const response = await status().catch(() => exit('Could not reach server'))
  if (constrains.views && constrains.views > response.max_views)
    exit(`Only a maximum of ${response.max_views} views allowed. ${constrains.views} given.`)
  if (constrains.minutes && constrains.minutes > response.max_expiration)
    exit(`Only a maximum of ${response.max_expiration} minutes allowed. ${constrains.minutes} given.`)
  return response
}