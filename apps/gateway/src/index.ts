import os from "node:os";
import { loadConfig } from "./config.js";
import { ensureBootstrapToken } from "./auth.js";
import { openDatabase } from "./db/index.js";
import { buildGateway } from "./app.js";
import { ControlLineDecoder } from "./control.js";

const config = loadConfig();
const database = openDatabase(config);
const bootstrapToken = ensureBootstrapToken(config, database.db);
const { app } = await buildGateway(config, database);

await app.listen({ host: config.host, port: config.port });
const lanAddresses = Object.values(os.networkInterfaces())
  .flatMap((entries) => entries ?? [])
  .filter((entry) => entry.family === "IPv4" && !entry.internal)
  .map((entry) => entry.address);

app.log.info(
  { dataDir: config.dataDir, dbPath: config.dbPath },
  "Gateway ready"
);
if (bootstrapToken) {
  app.log.warn(
    `First-run setup is available at http://127.0.0.1:${config.port}/setup; the token is intentionally not logged.`
  );
}
for (const address of lanAddresses) {
  app.log.info(`LAN access: http://${address}:${config.port}`);
}

let shuttingDown = false;
const shutdown = async (signal: string) => {
  if (shuttingDown) return;
  shuttingDown = true;
  app.log.info({ signal }, "Shutting down Gateway");
  await app.close();
  database.sqlite.close();
  process.exit(0);
};

process.on("SIGINT", () => void shutdown("SIGINT"));
process.on("SIGTERM", () => void shutdown("SIGTERM"));

const control = new ControlLineDecoder(
  () => void shutdown("supervisor-control")
);
process.stdin.setEncoding("utf8");
process.stdin.on("data", (chunk: string) => {
  try {
    control.push(chunk);
  } catch (error) {
    app.log.error(
      { error },
      "Gateway control channel rejected an oversized command"
    );
    void shutdown("invalid-control");
  }
});
process.stdin.resume();
