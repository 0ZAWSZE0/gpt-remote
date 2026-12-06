import type { GatewayConfig } from "../config.js";
import {
  clearBootstrapToken,
  readOwnerPassword,
  revokeAllSessions,
  setOwnerPassword,
} from "../auth.js";
import { ownerExists, type Db } from "../db/index.js";

export const MIN_OWNER_PASSWORD_LENGTH = 8;
export const MAX_OWNER_PASSWORD_LENGTH = 256;

export interface PasswordAdminStatus {
  configured: boolean;
  password: string | null;
}

export interface PasswordAdminUpdate {
  newPassword: string;
}

export type PasswordAdminErrorCode =
  | "invalid_password_payload"
  | "password_too_short"
  | "gateway_password_unavailable";

export interface PasswordAdminFailure {
  code: PasswordAdminErrorCode;
  message: string;
}

export type PasswordAdminResult =
  | { ok: true; status: PasswordAdminStatus }
  | { ok: false; error: PasswordAdminFailure };

export function passwordStatus(
  db: Db,
  config: GatewayConfig
): PasswordAdminResult {
  const configured = ownerExists(db);
  return {
    ok: true,
    status: {
      configured,
      password: configured ? readOwnerPassword(db, config) : null,
    },
  };
}

export async function updateOwnerPassword(
  db: Db,
  config: GatewayConfig,
  update: PasswordAdminUpdate
): Promise<PasswordAdminResult> {
  if (
    typeof update.newPassword !== "string" ||
    update.newPassword.length < MIN_OWNER_PASSWORD_LENGTH
  ) {
    return {
      ok: false,
      error: {
        code: "password_too_short",
        message: `Use at least ${MIN_OWNER_PASSWORD_LENGTH} characters.`,
      },
    };
  }
  if (update.newPassword.length > MAX_OWNER_PASSWORD_LENGTH) {
    return {
      ok: false,
      error: {
        code: "invalid_password_payload",
        message: `Use at most ${MAX_OWNER_PASSWORD_LENGTH} characters.`,
      },
    };
  }

  await setOwnerPassword(db, config, update.newPassword);
  revokeAllSessions(db);
  clearBootstrapToken(config);
  return {
    ok: true,
    status: { configured: true, password: update.newPassword },
  };
}
