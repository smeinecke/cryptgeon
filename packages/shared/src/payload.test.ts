import { describe, expect, it } from "vitest";
import { encode } from "@msgpack/msgpack";
import { packContent, unpackContent } from "./payload";
import { bytesToUtf8, utf8ToBytes, generateKey, encrypt } from "./crypto";
import { compress } from "./compression";

describe("payload", () => {
  it("round-trips a text note through the full pipeline", () => {
    const { data, extra, key } = packContent({ type: "text", text: "hello world" });
    expect(extra.length).toBe(0);
    const content = unpackContent(data, key);
    expect(content).toEqual({ type: "text", data: "hello world" });
  });

  it("round-trips with a password and sets extra", () => {
    const { data, extra, key } = packContent({ type: "text", text: "secret" }, "pw123");
    expect(extra.length).toBeGreaterThan(0);
    const content = unpackContent(data, key, extra);
    expect(content).toEqual({ type: "text", data: "secret" });
  });

  it("rejects tampered extra data", () => {
    const { data, extra, key } = packContent({ type: "text", text: "secret" }, "pw123");
    const tampered = new Uint8Array(extra);
    tampered[0] = (tampered[0] ?? 0) ^ 0xff;
    expect(() => unpackContent(data, key, tampered)).toThrow();
    expect(() => unpackContent(data, key)).toThrow();
  });

  it("round-trips files (FileDTO)", () => {
    const file = { name: "a.txt", mime: "text/plain", size: 5, data: utf8ToBytes("hello") };
    const { data, key } = packContent({ type: "files", files: [file] });
    const content = unpackContent(data, key);
    expect(content.type).toBe("files");
    if (content.type === "files") {
      expect(content.data).toHaveLength(1);
      expect(content.data[0]!.name).toBe("a.txt");
      expect(bytesToUtf8(content.data[0]!.data)).toBe("hello");
    }
  });

  it("normalizes malformed file entries instead of crashing the opener", () => {
    // Crafted plaintext: a note creator can encode entries with missing or
    // mistyped fields. The opener must not crash on them.
    const crafted = encode({
      type: "files",
      data: [
        { name: "ok.txt", mime: "text/plain", size: 2, data: utf8ToBytes("hi") },
        { data: Array.from(utf8ToBytes("x")) }, // no name/mime/size, data as plain array
        { name: "nodata.txt" }, // no data at all
      ],
    });
    const key = generateKey();
    const ct = encrypt(compress(crafted), key, new Uint8Array());
    const content = unpackContent(ct, key, new Uint8Array());
    if (content.type !== "files") throw new Error("expected files");
    expect(content.data[0]!.name).toBe("ok.txt");
    expect(content.data[1]!.name).toBe("file-1");
    expect(content.data[1]!.mime).toBe("application/octet-stream");
    expect(bytesToUtf8(content.data[1]!.data)).toBe("x");
    expect(content.data[2]!.data).toBeInstanceOf(Uint8Array);
    expect(content.data[2]!.size).toBe(0);
  });

  it("does not hang on crafted array-like data with huge length", () => {
    // A crafted entry can carry a plain object or string as data. Both are
    // array-like, and a huge length property would make the Uint8Array
    // constructor iterate billions of times, pinning the opener's CPU.
    const crafted = encode({
      type: "files",
      data: [
        { name: "evil.bin", data: { length: 4e9 } },
        { name: "evil2.bin", data: "AAAA" },
      ],
    });
    const key = generateKey();
    const ct = encrypt(compress(crafted), key, new Uint8Array());
    const start = Date.now();
    const content = unpackContent(ct, key, new Uint8Array());
    expect(Date.now() - start).toBeLessThan(1000);
    if (content.type !== "files") throw new Error("expected files");
    expect(content.data[0]!.data).toBeInstanceOf(Uint8Array);
    expect(content.data[0]!.data.length).toBe(0);
    expect(content.data[1]!.data.length).toBe(0);
  });

  it("rejects non-object file entries", () => {
    const crafted = encode({ type: "files", data: [null, "just-a-string"] });
    const key = generateKey();
    const ct = encrypt(compress(crafted), key, new Uint8Array());
    expect(() => unpackContent(ct, key, new Uint8Array())).toThrow("Malformed files payload");
  });
});