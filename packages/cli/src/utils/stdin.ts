export function getStdin(timeout: number = 1000): Promise<string> {
  return new Promise<string>((resolve, reject) => {
    // Interactive terminal: nothing is piped in, resolve immediately instead
    // of waiting out the timeout.
    if (process.stdin.isTTY) {
      resolve('')
      return
    }

    // Store the data from stdin in a buffer
    let buffer = ''
    let t: NodeJS.Timeout

    const stop = () => {
      process.stdin.removeListener('data', dataHandler)
      process.stdin.removeListener('end', endHandler)
      process.stdin.pause()
      resolve('')
    }

    // Stop waiting if nothing arrives within `timeout` ms - stdin is then
    // not a pipe anyone writes to (e.g. inherited from a parent process) and
    // waiting would hang the command. Once data does arrive the timer is
    // disarmed and the stream is read to its end.
    const arm = () => {
      clearTimeout(t)
      t = setTimeout(stop, timeout)
    }

    const dataHandler = (d: Buffer) => {
      buffer += d.toString()
      // Data is flowing, so a writer is attached and will close the stream:
      // wait for 'end' instead of timing out. Resolving here with a partial
      // or empty password would either corrupt the note or silently drop the
      // password the user piped in.
      clearTimeout(t)
    }
    const endHandler = () => {
      clearTimeout(t)
      resolve(buffer.trim())
    }

    arm()

    process.stdin.on('error', reject)
    process.stdin.on('data', dataHandler)
    process.stdin.on('end', endHandler)
  })
}
