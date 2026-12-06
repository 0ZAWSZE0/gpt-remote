import fs from "node:fs";
import path from "node:path";

const dataDir = process.env.GPT_REMOTE_DATA_DIR;
if (!dataDir) {
  process.stdout.write(
    JSON.stringify({
      ok: false,
      error: {
        code: "gateway_password_unavailable",
        message: "missing data dir",
      },
    })
  );
  process.exit(1);
}
fs.mkdirSync(dataDir, { recursive: true });
const statePath = path.join(dataDir, "password-admin-fixture.json");

function readState() {
  try {
    return JSON.parse(fs.readFileSync(statePath, "utf8"));
  } catch {
    return { configured: false, password: null };
  }
}

function write(value) {
  process.stdout.write(`${JSON.stringify(value)}\n`);
}

async function main() {
  const command = process.argv[2];
  const state = readState();
  if (command === "status") {
    write({
      ok: true,
      status: {
        configured: state.configured === true,
        password: state.password ?? null,
      },
    });
    return;
  }
  if (command !== "set") {
    write({
      ok: false,
      error: { code: "invalid_password_payload", message: "unknown command" },
    });
    process.exitCode = 2;
    return;
  }

  const chunks = [];
  for await (const chunk of process.stdin) chunks.push(Buffer.from(chunk));
  let payload;
  try {
    payload = JSON.parse(Buffer.concat(chunks).toString("utf8"));
  } catch {
    write({
      ok: false,
      error: { code: "invalid_password_payload", message: "invalid JSON" },
    });
    process.exitCode = 2;
    return;
  }
  if (
    typeof payload.newPassword !== "string" ||
    payload.newPassword.length < 8
  ) {
    write({
      ok: false,
      error: { code: "password_too_short", message: "too short" },
    });
    process.exitCode = 1;
    return;
  }
  fs.writeFileSync(
    statePath,
    JSON.stringify({
      configured: true,
      password: payload.newPassword,
    })
  );
  write({
    ok: true,
    status: { configured: true, password: payload.newPassword },
  });
}

main().catch(() => {
  write({
    ok: false,
    error: { code: "gateway_password_unavailable", message: "fixture failed" },
  });
  process.exit(1);
});
