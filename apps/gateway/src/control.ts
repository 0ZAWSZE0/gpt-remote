const MAX_CONTROL_LINE_BYTES = 2048;

type ShutdownCommand = Readonly<{ type: "shutdown" }>;

function isShutdownCommand(value: unknown): value is ShutdownCommand {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return false;
  }
  const entries = Object.entries(value);
  if (entries.length !== 1) return false;
  const entry = entries[0];
  return entry !== undefined && entry[0] === "type" && entry[1] === "shutdown";
}

export class ControlLineDecoder {
  readonly #onShutdown: () => void;
  #buffer = "";

  constructor(onShutdown: () => void) {
    this.#onShutdown = onShutdown;
  }

  push(chunk: string): void {
    this.#buffer += chunk;
    while (true) {
      const newline = this.#buffer.indexOf("\n");
      if (newline === -1) break;
      const line = this.#buffer.slice(0, newline).replace(/\r$/, "");
      this.#buffer = this.#buffer.slice(newline + 1);
      this.#dispatch(line);
    }
    if (Buffer.byteLength(this.#buffer, "utf8") > MAX_CONTROL_LINE_BYTES) {
      this.#buffer = "";
      throw new Error("Gateway control line exceeded the fixed size limit.");
    }
  }

  #dispatch(line: string): void {
    if (line.length > MAX_CONTROL_LINE_BYTES) return;
    let command: unknown;
    try {
      command = JSON.parse(line);
    } catch {
      return;
    }
    if (isShutdownCommand(command)) this.#onShutdown();
  }
}
