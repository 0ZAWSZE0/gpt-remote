import os from "node:os";
import { loadConfig } from "./config.js";
import { ensureBootstrapToken } from "./auth.js";
import { openDatabase } from "./db/index.js";
import { buildGateway } from "./app.js";

const config = loadConfig();
const database = openDatabase(config);
const bootstrapToken = ensureBootstrapToken(config, database.db);
const { app } = await buildGateway(config, database);

await app.listen({ host: config.host, port: config.port });
const lanAddresses = Object.values(os.networkInterfaces())
  .flatMap((entries) => entries ?? [])
  .filter((entry) => entry.family === "IPv4" && !entry.internal)
  .map((entry) => entry.address);

app.log.info({ dataDir: config.dataDir, dbPath: config.dbPath }, "Gateway ready");
if (bootstrapToken) {
  app.log.warn(
    `First-run setup: http://127.0.0.1:${config.port}/setup?token=${encodeURIComponent(bootstrapToken)}`,
  );
}
for (const address of lanAddresses) {
  app.log.info(`LAN access: http://${address}:${config.port}`);
}

const shutdown = async (signal: string) => {
  app.log.info({ signal }, "Shutting down Gateway");
  await app.close();
  database.sqlite.close();
  process.exit(0);
};

process.on("SIGINT", () => void shutdown("SIGINT"));
process.on("SIGTERM", () => void shutdown("SIGTERM"));
