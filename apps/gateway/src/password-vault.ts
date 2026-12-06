import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import type { GatewayConfig } from "./config.js";

const KEY_FILE_NAME = "owner-password.key";
const KEY_BYTES = 32;
const IV_BYTES = 12;
const VERSION = "v1";

function keyPath(config: GatewayConfig): string {
  return path.join(config.dataDir, KEY_FILE_NAME);
}

function decodeKey(value: string): Buffer {
  const key = Buffer.from(value.trim(), "base64url");
  if (key.length !== KEY_BYTES) {
    throw new Error("The local owner-password key is invalid.");
  }
  return key;
}

function getOrCreateKey(config: GatewayConfig): Buffer {
  const file = keyPath(config);
  try {
    return decodeKey(fs.readFileSync(file, "utf8"));
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "ENOENT") throw error;
  }

  fs.mkdirSync(config.dataDir, { recursive: true });
  const generated = crypto.randomBytes(KEY_BYTES);
  try {
    fs.writeFileSync(file, generated.toString("base64url"), {
      encoding: "utf8",
      flag: "wx",
      mode: 0o600,
    });
    return generated;
  } catch (error) {
    if ((error as NodeJS.ErrnoException).code !== "EEXIST") throw error;
    return decodeKey(fs.readFileSync(file, "utf8"));
  }
}

export function encryptOwnerPassword(
  config: GatewayConfig,
  password: string
): string {
  const iv = crypto.randomBytes(IV_BYTES);
  const cipher = crypto.createCipheriv(
    "aes-256-gcm",
    getOrCreateKey(config),
    iv
  );
  const ciphertext = Buffer.concat([
    cipher.update(password, "utf8"),
    cipher.final(),
  ]);
  const tag = cipher.getAuthTag();
  return [
    VERSION,
    iv.toString("base64url"),
    tag.toString("base64url"),
    ciphertext.toString("base64url"),
  ].join(".");
}

export function decryptOwnerPassword(
  config: GatewayConfig,
  value: string
): string {
  const parts = value.split(".");
  if (parts.length !== 4 || parts[0] !== VERSION) {
    throw new Error("The local owner-password record is invalid.");
  }
  const [, ivText, tagText, ciphertextText] = parts;
  if (!ivText || !tagText || !ciphertextText) {
    throw new Error("The local owner-password record is invalid.");
  }
  const iv = Buffer.from(ivText, "base64url");
  const tag = Buffer.from(tagText, "base64url");
  const ciphertext = Buffer.from(ciphertextText, "base64url");
  if (iv.length !== IV_BYTES || tag.length !== 16) {
    throw new Error("The local owner-password record is invalid.");
  }
  const decipher = crypto.createDecipheriv(
    "aes-256-gcm",
    getOrCreateKey(config),
    iv
  );
  decipher.setAuthTag(tag);
  return Buffer.concat([
    decipher.update(ciphertext),
    decipher.final(),
  ]).toString("utf8");
}
