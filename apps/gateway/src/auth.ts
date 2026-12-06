import crypto from "node:crypto";
import fs from "node:fs";
import { and, eq, isNull } from "drizzle-orm";
import type { Db } from "./db/index.js";
import { ownerExists } from "./db/index.js";
import { owner, sessions } from "./db/schema.js";
import type { GatewayConfig } from "./config.js";
import {
  decryptOwnerPassword,
  encryptOwnerPassword,
} from "./password-vault.js";

export const SESSION_COOKIE = "gpt_remote_session";
const DAY_MS = 24 * 60 * 60 * 1000;

export function sha256Hex(value: string | Buffer): string {
  return crypto.createHash("sha256").update(value).digest("hex");
}

export function randomToken(bytes = 32): string {
  return crypto.randomBytes(bytes).toString("base64url");
}

export function ensureBootstrapToken(
  config: GatewayConfig,
  db: Db
): string | null {
  if (ownerExists(db)) {
    fs.rmSync(config.bootstrapTokenPath, { force: true });
    return null;
  }

  try {
    const existing = fs.readFileSync(config.bootstrapTokenPath, "utf8").trim();
    if (existing.length >= 32) return existing;
  } catch {
    // Generate a fresh token below.
  }

  const token = randomToken(32);
  fs.mkdirSync(config.dataDir, { recursive: true });
  fs.writeFileSync(config.bootstrapTokenPath, token, {
    encoding: "utf8",
    mode: 0o600,
  });
  return token;
}

export function bootstrapTokenMatches(
  config: GatewayConfig,
  candidate: string
): boolean {
  try {
    const expected = fs.readFileSync(config.bootstrapTokenPath, "utf8").trim();
    const a = Buffer.from(sha256Hex(expected), "hex");
    const b = Buffer.from(sha256Hex(candidate), "hex");
    return a.length === b.length && crypto.timingSafeEqual(a, b);
  } catch {
    return false;
  }
}

export async function setOwnerPassword(
  db: Db,
  config: GatewayConfig,
  password: string
): Promise<string> {
  const passwordValue = encryptOwnerPassword(config, password);
  const now = Date.now();
  db.insert(owner)
    .values({ id: 1, passwordValue, createdAt: now, updatedAt: now })
    .onConflictDoUpdate({
      target: owner.id,
      set: { passwordValue, updatedAt: now },
    })
    .run();
  return password;
}

export function readOwnerPassword(
  db: Db,
  config: GatewayConfig
): string | null {
  const row = db.select().from(owner).where(eq(owner.id, 1)).get();
  if (!row?.passwordValue) return null;
  return decryptOwnerPassword(config, row.passwordValue);
}

export async function verifyOwnerPassword(
  db: Db,
  config: GatewayConfig,
  password: string
): Promise<boolean> {
  const expected = readOwnerPassword(db, config);
  if (expected === null) return false;
  const expectedBytes = Buffer.from(expected, "utf8");
  const candidateBytes = Buffer.from(password, "utf8");
  return (
    expectedBytes.length === candidateBytes.length &&
    crypto.timingSafeEqual(expectedBytes, candidateBytes)
  );
}

export interface SessionIdentity {
  sessionId: string;
  expiresAt: number;
}

export function createSession(
  db: Db,
  config: GatewayConfig
): { token: string; identity: SessionIdentity } {
  const id = crypto.randomUUID();
  const token = randomToken(32);
  const now = Date.now();
  const expiresAt = now + config.sessionDays * DAY_MS;
  db.insert(sessions)
    .values({
      id,
      tokenHash: sha256Hex(token),
      createdAt: now,
      lastSeenAt: now,
      expiresAt,
      revokedAt: null,
    })
    .run();
  return { token, identity: { sessionId: id, expiresAt } };
}

export function authenticateSession(
  db: Db,
  config: GatewayConfig,
  token: string | undefined
): SessionIdentity | null {
  if (!token) return null;
  const tokenHash = sha256Hex(token);
  const row = db
    .select()
    .from(sessions)
    .where(and(eq(sessions.tokenHash, tokenHash), isNull(sessions.revokedAt)))
    .get();
  const now = Date.now();
  if (!row || row.expiresAt <= now) return null;

  const expiresAt = now + config.sessionDays * DAY_MS;
  db.update(sessions)
    .set({ lastSeenAt: now, expiresAt })
    .where(eq(sessions.id, row.id))
    .run();
  return { sessionId: row.id, expiresAt };
}

export function isSessionActive(db: Db, sessionId: string): boolean {
  const row = db
    .select({ expiresAt: sessions.expiresAt, revokedAt: sessions.revokedAt })
    .from(sessions)
    .where(eq(sessions.id, sessionId))
    .get();
  return Boolean(row && row.revokedAt === null && row.expiresAt > Date.now());
}

export function revokeSession(db: Db, sessionId: string): void {
  db.update(sessions)
    .set({ revokedAt: Date.now() })
    .where(eq(sessions.id, sessionId))
    .run();
}

export function revokeAllSessions(db: Db): void {
  db.update(sessions)
    .set({ revokedAt: Date.now() })
    .where(isNull(sessions.revokedAt))
    .run();
}

export function clearBootstrapToken(config: GatewayConfig): void {
  fs.rmSync(config.bootstrapTokenPath, { force: true });
}
