#!/usr/bin/env node

import { createHash } from "node:crypto";
import { createRequire } from "node:module";
import fs from "node:fs";
import path from "node:path";
import process from "node:process";

const root = path.resolve(import.meta.dirname, "..");
const require = createRequire(
  path.join(root, "apps", "gateway", "package.json")
);
const Database = require("better-sqlite3");

function argument(name) {
  const index = process.argv.indexOf(name);
  return index >= 0 ? process.argv[index + 1] : undefined;
}

function migrationFiles() {
  const directory = path.join(root, "apps", "gateway", "drizzle");
  return fs
    .readdirSync(directory)
    .filter((name) => name.endsWith(".sql"))
    .sort()
    .map((name) => ({
      tag: path.basename(name, ".sql"),
      sha256: createHash("sha256")
        .update(fs.readFileSync(path.join(directory, name)))
        .digest("hex"),
    }));
}

function holdLegacy() {
  const source = path.resolve(argument("--source") ?? "");
  const readyFile = path.resolve(argument("--ready-file") ?? "");
  if (!argument("--source") || !argument("--ready-file")) {
    throw new Error("--source and --ready-file are required");
  }
  fs.mkdirSync(source, { recursive: true });
  fs.mkdirSync(path.dirname(readyFile), { recursive: true });
  for (const suffix of ["", "-wal", "-shm"]) {
    fs.rmSync(path.join(source, `gpt-remote.db${suffix}`), { force: true });
  }
  const database = new Database(path.join(source, "gpt-remote.db"));
  database.pragma("journal_mode = WAL");
  database.pragma("wal_autocheckpoint = 0");
  database.pragma("foreign_keys = ON");
  const initialSql = fs.readFileSync(
    path.join(root, "apps", "gateway", "drizzle", "0000_initial.sql"),
    "utf8"
  );
  database.exec(initialSql);
  database.exec(`
    CREATE TABLE __drizzle_migrations (
      id INTEGER PRIMARY KEY,
      hash TEXT NOT NULL,
      created_at INTEGER NOT NULL
    );
  `);
  const insertMigration = database.prepare(
    "INSERT INTO __drizzle_migrations(id, hash, created_at) VALUES (?, ?, ?)"
  );
  migrationFiles().forEach((migration, index) => {
    insertMigration.run(index + 1, migration.sha256, index + 1);
  });
  database.pragma("wal_checkpoint(TRUNCATE)");
  database
    .prepare("INSERT INTO settings(key, value) VALUES (?, ?)")
    .run("wal-only-acceptance-marker", "present");
  fs.writeFileSync(
    path.join(source, "bootstrap-token"),
    "fixture-bootstrap-token-not-a-secret\n",
    "utf8"
  );
  const ready = {
    source,
    database: path.join(source, "gpt-remote.db"),
    wal: path.join(source, "gpt-remote.db-wal"),
    migrations: migrationFiles(),
    marker: "present",
  };
  fs.writeFileSync(readyFile, JSON.stringify(ready, null, 2), "utf8");
  process.stdout.write(`LEGACY_FIXTURE_READY=${readyFile}\n`);
  process.stdin.setEncoding("utf8");
  process.stdin.once("data", () => {
    database.close();
    process.exit(0);
  });
  process.stdin.resume();
}

function inspectSupervisor() {
  const databasePath = path.resolve(argument("--database") ?? "");
  if (!argument("--database")) throw new Error("--database is required");
  const database = new Database(databasePath, {
    readonly: true,
    fileMustExist: true,
  });
  try {
    const desired = database
      .prepare(
        "SELECT service_id, desired_state, updated_at_ms FROM service_desired_state ORDER BY service_id"
      )
      .all();
    process.stdout.write(
      JSON.stringify(
        {
          database: databasePath,
          userVersion: database.pragma("user_version", { simple: true }),
          desiredStates: desired,
        },
        null,
        2
      )
    );
  } finally {
    database.close();
  }
}

function inspect() {
  const databasePath = path.resolve(argument("--database") ?? "");
  if (!argument("--database")) throw new Error("--database is required");
  const database = new Database(databasePath, {
    readonly: true,
    fileMustExist: true,
  });
  try {
    const migrations = database
      .prepare(
        "SELECT id, hash, created_at FROM __drizzle_migrations ORDER BY id"
      )
      .all();
    const marker = database
      .prepare("SELECT value FROM settings WHERE key = ?")
      .get("wal-only-acceptance-marker");
    process.stdout.write(
      JSON.stringify(
        {
          database: databasePath,
          migrationCount: migrations.length,
          migrations,
          walOnlyMarker: marker?.value ?? null,
        },
        null,
        2
      )
    );
  } finally {
    database.close();
  }
}

const command = process.argv[2];
if (command === "hold-legacy") holdLegacy();
else if (command === "inspect") inspect();
else if (command === "inspect-supervisor") inspectSupervisor();
else throw new Error(`unknown command: ${command}`);
