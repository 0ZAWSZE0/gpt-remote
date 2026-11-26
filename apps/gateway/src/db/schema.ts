import { sqliteTable, text, integer, primaryKey } from "drizzle-orm/sqlite-core";

export const settings = sqliteTable("settings", {
  key: text("key").primaryKey(),
  value: text("value").notNull(),
});

export const owner = sqliteTable("owner", {
  id: integer("id").primaryKey(),
  passwordHash: text("password_hash").notNull(),
  createdAt: integer("created_at").notNull(),
  updatedAt: integer("updated_at").notNull(),
});

export const sessions = sqliteTable("sessions", {
  id: text("id").primaryKey(),
  tokenHash: text("token_hash").notNull().unique(),
  createdAt: integer("created_at").notNull(),
  lastSeenAt: integer("last_seen_at").notNull(),
  expiresAt: integer("expires_at").notNull(),
  revokedAt: integer("revoked_at"),
});

export const hosts = sqliteTable("hosts", {
  id: text("id").primaryKey(),
  name: text("name").notNull(),
  publicKey: text("public_key"),
  status: text("status").notNull(),
  platform: text("platform"),
  agentVersion: text("agent_version"),
  capabilitiesJson: text("capabilities_json").notNull().default("[]"),
  pendingCodeHash: text("pending_code_hash"),
  enrollmentExpiresAt: integer("enrollment_expires_at"),
  enrolledAt: integer("enrolled_at"),
  lastSeenAt: integer("last_seen_at"),
});

export const threadSummaries = sqliteTable(
  "thread_summaries",
  {
    hostId: text("host_id")
      .notNull()
      .references(() => hosts.id, { onDelete: "cascade" }),
    threadId: text("thread_id").notNull(),
    projectId: text("project_id"),
    title: text("title").notNull(),
    preview: text("preview").notNull().default(""),
    status: text("status").notNull(),
    updatedAt: integer("updated_at").notNull(),
    cachedAt: integer("cached_at").notNull(),
  },
  (table) => [primaryKey({ columns: [table.hostId, table.threadId] })],
);

export const leases = sqliteTable(
  "leases",
  {
    hostId: text("host_id").notNull(),
    threadId: text("thread_id").notNull(),
    connectionId: text("connection_id").notNull(),
    deviceLabel: text("device_label").notNull(),
    acquiredAt: integer("acquired_at").notNull(),
    heartbeatAt: integer("heartbeat_at").notNull(),
    staleAt: integer("stale_at").notNull(),
    turnId: text("turn_id"),
  },
  (table) => [primaryKey({ columns: [table.hostId, table.threadId] })],
);

export type HostRecord = typeof hosts.$inferSelect;
export type LeaseRecord = typeof leases.$inferSelect;
export type ThreadSummaryRecord = typeof threadSummaries.$inferSelect;
