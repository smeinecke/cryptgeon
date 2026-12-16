import { encode, decode } from "@msgpack/msgpack";

import type { ServerNote, Status } from "./types.js";

export class PayloadTooLargeError extends Error {
  constructor(
    public readonly maxSize: number | undefined,
    public readonly actualSize: number | undefined,
  ) {
    super("payload too large");
    this.name = "PayloadTooLargeError";
  }
}

let server = "";

export function setServer(url: string) {
  server = url.replace(/\/+$/, "");
}

export function getServer() {
  return server;
}

function api(path: string) {
  return `${server}/api/v3/${path}`;
}

export async function create(note: ServerNote, maxSize?: number): Promise<{ id: string }> {
  const body = encode(note);
  // Exact pre-flight size check: the server limits the request body, which is
  // larger than the plaintext (compression of incompressible data can expand
  // slightly, plus encryption and msgpack framing overhead), so validating
  // plaintext size client-side would be wrong at the boundary.
  if (maxSize !== undefined && body.byteLength > maxSize) {
    throw new PayloadTooLargeError(maxSize, body.byteLength);
  }
  const res = await fetch(api("notes"), {
    method: "POST",
    headers: { "content-type": "application/msgpack" },
    body,
  });
  if (res.status === 413) throw new PayloadTooLargeError(maxSize, body.byteLength);
  if (!res.ok) throw new Error("create failed");
  const buf = await res.arrayBuffer();
  const data = decode(new Uint8Array(buf)) as any;
  if (typeof data?.id !== "string") throw new Error("invalid response");
  return { id: data.id };
}

export async function info(id: string): Promise<ServerNote["meta"] | null> {
  const res = await fetch(api(`notes/${encodeURIComponent(id)}`));
  if (!res.ok) return null;
  const buf = await res.arrayBuffer();
  const data = decode(new Uint8Array(buf)) as any;
  const meta = data?.meta as ServerNote["meta"] | undefined;
  if (!meta) return null;
  if (meta.extra && !(meta.extra instanceof Uint8Array)) meta.extra = new Uint8Array(meta.extra as any);
  return meta;
}

export async function get(id: string): Promise<ServerNote | null> {
  const res = await fetch(api(`notes/${encodeURIComponent(id)}`), { method: "DELETE" });
  if (!res.ok) return null;
  const buf = await res.arrayBuffer();
  const data = decode(new Uint8Array(buf)) as any;
  const meta = (data?.meta ?? {}) as ServerNote["meta"];
  if (meta?.extra && !(meta.extra instanceof Uint8Array)) meta.extra = new Uint8Array(meta.extra as any);
  const d = data.data;
  return { meta, data: d instanceof Uint8Array ? d : new Uint8Array(d) } satisfies ServerNote;
}

export async function status(): Promise<Status> {
  const res = await fetch(api("status"));
  if (!res.ok) throw new Error("status failed");
  return res.json();
}