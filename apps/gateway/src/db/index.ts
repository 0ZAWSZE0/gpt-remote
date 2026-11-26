import fs from "node:fs";
import path from "node:path";
import Database from "better-sqlite3";
import { drizzle, type BetterSQLite3Database } from "drizzle-orm/better-sqlite3";
import { migrate } from "drizzle-orm/better-sqlite3/migrator";
import { eq } from "drizzle-orm";
import type { GatewayConfig } from "../config.js";
import { gatewayPackageRoot } from "../config.js";
import * as schema from "./schema.js";

export type Db = BetterSQLite3Database<typeof schema>;

export interface DatabaseContext {
  sqlite: Database.Database;
  db: Db;
}

export function openDatabase(config: GatewayConfig): DatabaseContext {
  fs.mkdirSync(config.dataDir, { recursive: true });
  const sqlite = new Database(config.dbPath);
  sqlite.pragma("journal_mode = WAL");
  sqlite.pragma("foreign_keys = ON");
  sqlite.pragma("busy_timeout = 5000");
  const db = drizzle(sqlite, { schema });
  migrate(db, { migrationsFolder: path.join(gatewayPackageRoot, "drizzle") });
  return { sqlite, db };
}

export function getSetting(db: Db, key: string): string | null {
  return db.select().from(schema.settings).where(eq(schema.settings.key, key)).get()?.value ?? null;
}

export function setSetting(db: Db, key: string, value: string): void {
  db.insert(schema.settings)
    .values({ key, value })
    .onConflictDoUpdate({ target: schema.settings.key, set: { value } })
    .run();
}

export function ownerExists(db: Db): boolean {
  return Boolean(db.select({ id: schema.owner.id }).from(schema.owner).where(eq(schema.owner.id, 1)).get());
}
