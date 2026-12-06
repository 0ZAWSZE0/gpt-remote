import { loadConfig } from "../config.js";
import { openDatabase } from "../db/index.js";
import {
  MAX_OWNER_PASSWORD_LENGTH,
  passwordStatus,
  updateOwnerPassword,
  type PasswordAdminFailure,
  type PasswordAdminUpdate,
} from "./password-admin-lib.js";

function writeResult(result: unknown): void {
  process.stdout.write(`${JSON.stringify(result)}\n`);
}

function failure(code: PasswordAdminFailure["code"], message: string) {
  return { ok: false, error: { code, message } };
}

async function readStdin(): Promise<string> {
  const chunks: Buffer[] = [];
  let total = 0;
  for await (const chunk of process.stdin) {
    const buffer = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
    total += buffer.length;
    if (total > 16 * 1024) {
      throw new Error("Password admin input is too large.");
    }
    chunks.push(buffer);
  }
  return Buffer.concat(chunks).toString("utf8");
}

function parseUpdate(value: unknown): PasswordAdminUpdate | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return null;
  }
  const record = value as Record<string, unknown>;
  const keys = Object.keys(record);
  if (
    keys.some((key) => key !== "currentPassword" && key !== "newPassword") ||
    typeof record.newPassword !== "string" ||
    !(
      record.currentPassword === null ||
      record.currentPassword === undefined ||
      typeof record.currentPassword === "string"
    ) ||
    record.newPassword.length > MAX_OWNER_PASSWORD_LENGTH
  ) {
    return null;
  }
  return { newPassword: record.newPassword };
}

async function main(): Promise<void> {
  const command = process.argv[2];
  const config = loadConfig();
  const database = openDatabase(config);
  try {
    if (command === "status") {
      writeResult(passwordStatus(database.db, config));
      return;
    }
    if (command !== "set") {
      writeResult(
        failure(
          "invalid_password_payload",
          "Use password-admin status or password-admin set."
        )
      );
      process.exitCode = 2;
      return;
    }

    let parsed: unknown;
    try {
      parsed = JSON.parse(await readStdin());
    } catch {
      writeResult(
        failure(
          "invalid_password_payload",
          "The password update payload is not valid JSON."
        )
      );
      process.exitCode = 2;
      return;
    }
    const update = parseUpdate(parsed);
    if (!update) {
      writeResult(
        failure(
          "invalid_password_payload",
          "Use newPassword; currentPassword is accepted only for compatibility."
        )
      );
      process.exitCode = 2;
      return;
    }

    const result = await updateOwnerPassword(database.db, config, update);
    writeResult(result);
    if (!result.ok) process.exitCode = 1;
  } catch {
    writeResult(
      failure(
        "gateway_password_unavailable",
        "The Gateway password database is unavailable."
      )
    );
    process.exitCode = 1;
  } finally {
    database.sqlite.close();
  }
}

void main();
