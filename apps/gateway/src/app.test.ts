import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { buildGateway, type BuiltGateway } from "./app.js";
import { SESSION_COOKIE, ensureBootstrapToken } from "./auth.js";
import type { GatewayConfig } from "./config.js";
import { openDatabase, type DatabaseContext } from "./db/index.js";

interface TestContext {
  directory: string;
  config: GatewayConfig;
  database: DatabaseContext;
  gateway: BuiltGateway;
  bootstrapToken: string;
}

let context: TestContext;

beforeEach(async () => {
  const directory = mkdtempSync(path.join(tmpdir(), "gpt-remote-gateway-"));
  const webDistDir = path.join(directory, "web");
  mkdirSync(path.join(webDistDir, "assets"), { recursive: true });
  writeFileSync(path.join(webDistDir, "index.html"), "<!doctype html><title>GPT Remote Test</title>");
  writeFileSync(path.join(webDistDir, "assets", "app.js"), "console.log(\"ok\")");
  const config: GatewayConfig = {
    host: "127.0.0.1",
    port: 0,
    dataDir: directory,
    dbPath: path.join(directory, "gateway.db"),
    webDistDir,
    sessionDays: 30,
    bootstrapTokenPath: path.join(directory, "bootstrap-token"),
  };
  const database = openDatabase(config);
  const bootstrapToken = ensureBootstrapToken(config, database.db);
  if (!bootstrapToken) throw new Error("bootstrap token was not created");
  const gateway = await buildGateway(config, database, { logger: false });
  context = { directory, config, database, gateway, bootstrapToken };
});

afterEach(async () => {
  await context.gateway.app.close();
  context.database.sqlite.close();
  rmSync(context.directory, { recursive: true, force: true });
});

describe("Gateway owner authentication", () => {
  it("reports signed-out state without an HTTP error", async () => {
    const response = await context.gateway.app.inject({ method: "GET", url: "/api/me" });
    expect(response.statusCode).toBe(200);
    expect(response.json()).toEqual({ authenticated: false });
  });

  it("sets up the owner, authenticates the session, and rejects bad passwords", async () => {
    const setup = await context.gateway.app.inject({
      method: "POST",
      url: "/api/setup",
      payload: { token: context.bootstrapToken, password: "correct-horse-battery" },
    });
    expect(setup.statusCode).toBe(200);
    const cookie = setup.cookies.find((item) => item.name === SESSION_COOKIE);
    expect(cookie?.value).toBeTruthy();

    const me = await context.gateway.app.inject({
      method: "GET",
      url: "/api/me",
      headers: { cookie: `${SESSION_COOKIE}=${cookie?.value}` },
    });
    expect(me.statusCode).toBe(200);
    expect(me.json()).toMatchObject({ authenticated: true, sessionId: expect.any(String) });
    expect(me.cookies.some((item) => item.name === SESSION_COOKIE)).toBe(true);

    const hostsWithoutSession = await context.gateway.app.inject({ method: "GET", url: "/api/hosts" });
    expect(hostsWithoutSession.statusCode).toBe(401);

    const badLogin = await context.gateway.app.inject({
      method: "POST",
      url: "/api/login",
      payload: { password: "wrong-password" },
    });
    expect(badLogin.statusCode).toBe(401);

    const login = await context.gateway.app.inject({
      method: "POST",
      url: "/api/login",
      payload: { password: "correct-horse-battery" },
    });
    expect(login.statusCode).toBe(200);
    expect(login.cookies.some((item) => item.name === SESSION_COOKIE)).toBe(true);
  });

  it("serves SPA routes while keeping missing assets as 404", async () => {
    const root = await context.gateway.app.inject({ method: "GET", url: "/" });
    expect(root.statusCode).toBe(200);
    expect(root.body).toContain("GPT Remote Test");

    const route = await context.gateway.app.inject({ method: "GET", url: "/thread/example" });
    expect(route.statusCode).toBe(200);
    expect(route.headers["content-type"]).toContain("text/html");
    expect(route.body).toContain("GPT Remote Test");

    const asset = await context.gateway.app.inject({ method: "GET", url: "/assets/app.js" });
    expect(asset.statusCode).toBe(200);
    expect(asset.headers["content-type"]).toContain("javascript");

    const missingAsset = await context.gateway.app.inject({ method: "GET", url: "/assets/missing.js" });
    expect(missingAsset.statusCode).toBe(404);

    const unknownApi = await context.gateway.app.inject({ method: "GET", url: "/api/missing" });
    expect(unknownApi.statusCode).toBe(404);
  });
  it("rejects setup replay after the owner exists", async () => {
    const first = await context.gateway.app.inject({
      method: "POST",
      url: "/api/setup",
      payload: { token: context.bootstrapToken, password: "first-password" },
    });
    expect(first.statusCode).toBe(200);
    const replay = await context.gateway.app.inject({
      method: "POST",
      url: "/api/setup",
      payload: { token: context.bootstrapToken, password: "second-password" },
    });
    expect(replay.statusCode).toBe(409);
  });
});