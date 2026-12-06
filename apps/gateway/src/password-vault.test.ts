import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import type { GatewayConfig } from "./config.js";
import {
  decryptOwnerPassword,
  encryptOwnerPassword,
} from "./password-vault.js";

const roots: string[] = [];

function config(dataDir?: string): GatewayConfig {
  const root =
    dataDir ?? fs.mkdtempSync(path.join(os.tmpdir(), "gpt-remote-vault-"));
  if (!dataDir) roots.push(root);
  return {
    host: "127.0.0.1",
    port: 8787,
    dataDir: root,
    dbPath: path.join(root, "gpt-remote.db"),
    webDistDir: path.join(root, "web"),
    sessionDays: 30,
    bootstrapTokenPath: path.join(root, "bootstrap-token"),
  };
}

afterEach(() => {
  for (const root of roots.splice(0)) {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

describe("Gateway owner password vault", () => {
  it("round-trips the same password without storing plaintext", () => {
    const gatewayConfig = config();
    const password = "correct-horse-battery-staple";
    const encrypted = encryptOwnerPassword(gatewayConfig, password);

    expect(encrypted).not.toContain(password);
    expect(decryptOwnerPassword(gatewayConfig, encrypted)).toBe(password);
    expect(
      fs.existsSync(path.join(gatewayConfig.dataDir, "owner-password.key"))
    ).toBe(true);
  });

  it("fails closed when the local key is missing", () => {
    const source = config();
    const encrypted = encryptOwnerPassword(source, "first-password");
    const other = config();

    expect(() => decryptOwnerPassword(other, encrypted)).toThrow();
  });
});
