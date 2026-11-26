import { describe, expect, it, vi } from "vitest";
import { ControlLineDecoder } from "./control.js";

describe("Gateway typed control channel", () => {
  it("dispatches only the fixed shutdown command", () => {
    const shutdown = vi.fn();
    const decoder = new ControlLineDecoder(shutdown);

    decoder.push('{"type":"shutdown"}\n');

    expect(shutdown).toHaveBeenCalledTimes(1);
  });

  it("decodes split chunks without accepting arbitrary command strings", () => {
    const shutdown = vi.fn();
    const decoder = new ControlLineDecoder(shutdown);

    decoder.push('{"type":"shut');
    decoder.push('down"}\nshutdown\n');
    decoder.push('{"type":"shutdown","extra":true}\n');

    expect(shutdown).toHaveBeenCalledTimes(1);
  });

  it("bounds an unterminated control line", () => {
    const shutdown = vi.fn();
    const decoder = new ControlLineDecoder(shutdown);

    decoder.push("x".repeat(2048));

    expect(() => decoder.push("x")).toThrow(/control line/i);
    expect(shutdown).not.toHaveBeenCalled();
  });
});
