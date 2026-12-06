import { loadConfig } from "../config.js";
import { revokeAllSessions, setOwnerPassword } from "../auth.js";
import { openDatabase } from "../db/index.js";

async function promptHidden(label: string): Promise<string> {
  if (!process.stdin.isTTY || !process.stdin.setRawMode) {
    throw new Error(
      "Interactive password entry requires a terminal. Set GPT_REMOTE_NEW_PASSWORD for scripted use."
    );
  }
  return new Promise((resolve, reject) => {
    const stdin = process.stdin;
    const stdout = process.stdout;
    let value = "";
    const cleanup = () => {
      stdin.off("data", onData);
      stdin.setRawMode(false);
      stdin.pause();
    };
    const onData = (chunk: Buffer) => {
      for (const character of chunk.toString("utf8")) {
        if (character === "\u0003") {
          cleanup();
          stdout.write("\n");
          reject(new Error("Cancelled"));
          return;
        }
        if (character === "\r" || character === "\n") {
          cleanup();
          stdout.write("\n");
          resolve(value);
          return;
        }
        if (character === "\u007f" || character === "\b") {
          if (value.length > 0) {
            value = value.slice(0, -1);
            stdout.write("\b \b");
          }
          continue;
        }
        value += character;
        stdout.write("*");
      }
    };
    stdout.write(label);
    stdin.setEncoding("utf8");
    stdin.setRawMode(true);
    stdin.resume();
    stdin.on("data", onData);
  });
}

async function main(): Promise<void> {
  const config = loadConfig();
  const database = openDatabase(config);
  try {
    let password = process.env.GPT_REMOTE_NEW_PASSWORD;
    if (!password) {
      password = await promptHidden("New owner password: ");
      const confirmation = await promptHidden("Confirm password: ");
      if (password !== confirmation) throw new Error("Passwords do not match");
    }
    if (password.length < 8) throw new Error("Use at least 8 characters");
    await setOwnerPassword(database.db, config, password);
    revokeAllSessions(database.db);
    console.log("Owner password updated. All existing sessions were revoked.");
  } finally {
    database.sqlite.close();
  }
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : String(error));
  process.exitCode = 1;
});
