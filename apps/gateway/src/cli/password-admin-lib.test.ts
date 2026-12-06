import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { afterEach, describe, expect, it } from "vitest";
import {
  authenticateSession,
  createSession,
  verifyOwnerPassword,
} from "../auth.js";
import type { GatewayConfig } from "../config.js";
import { openDatabase, type DatabaseContext } from "../db/index.js";
import { passwordStatus, updateOwnerPassword } from "./password-admin-lib.js";

const contexts: Array<{ database: DatabaseContext; root: string }> = [];

function context(): { database: DatabaseContext; config: GatewayConfig } {
  const root = fs.mkdtempSync(
    path.join(os.tmpdir(), "gpt-remote-password-admin-")
  );
  const config: GatewayConfig = {
    host: "127.0.0.1",
    port: 8787,
    dataDir: root,
    dbPath: path.join(root, "gpt-remote.db"),
    webDistDir: path.join(root, "web"),
    sessionDays: 30,
    bootstrapTokenPath: path.join(root, "bootstrap-token"),
  };
  const database = openDatabase(config);
  contexts.push({ database, root });
  return { database, config };
}

afterEach(() => {
  for (const { database, root } of contexts.splice(0)) {
    database.sqlite.close();
    fs.rmSync(root, { recursive: true, force: true });
  }
});

describe("Gateway password administration", () => {
  it("supports repeatable changes without a previous password and revokes sessions", async () => {
    const { database, config } = context();
    expect(passwordStatus(database.db, config)).toEqual({
      ok: true,
      status: { configured: false, password: null },
    });
    fs.writeFileSync(config.bootstrapTokenPath, "bootstrap-token");

    const initial = await updateOwnerPassword(database.db, config, {
      newPassword: "first-owner-password",
    });
    expect(initial).toMatchObject({
      ok: true,
      status: { configured: true, password: "first-owner-password" },
    });
    expect(fs.existsSync(config.bootstrapTokenPath)).toBe(false);
    expect(passwordStatus(database.db, config)).toMatchObject({
      ok: true,
      status: { configured: true, password: "first-owner-password" },
    });

    const session = createSession(database.db, config);
    expect(
      authenticateSession(database.db, config, session.token)
    ).not.toBeNull();

    const changed = await updateOwnerPassword(database.db, config, {
      newPassword: "second-owner-password",
    });
    expect(changed.ok).toBe(true);
    expect(
      await verifyOwnerPassword(database.db, config, "first-owner-password")
    ).toBe(false);
    expect(
      await verifyOwnerPassword(database.db, config, "second-owner-password")
    ).toBe(true);
    expect(authenticateSession(database.db, config, session.token)).toBeNull();
  });

  it("rejects passwords shorter than eight characters without changing state", async () => {
    const { database, config } = context();
    const result = await updateOwnerPassword(database.db, config, {
      newPassword: "short",
    });
    expect(result).toMatchObject({
      ok: false,
      error: { code: "password_too_short" },
    });
    expect(passwordStatus(database.db, config)).toEqual({
      ok: true,
      status: { configured: false, password: null },
    });
  });
});
