import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import type { WebSocket } from "ws";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { buildGateway, type BuiltGateway } from "./app.js";
import { SESSION_COOKIE, ensureBootstrapToken } from "./auth.js";
import type { GatewayConfig } from "./config.js";
import { openDatabase, type DatabaseContext } from "./db/index.js";
import { hosts } from "./db/schema.js";

interface TestContext {
  directory: string;
  config: GatewayConfig;
  database: DatabaseContext;
  gateway: BuiltGateway;
  bootstrapToken: string;
}

let context: TestContext;
const DAY_MS = 24 * 60 * 60 * 1000;

function sessionHeader(token: string): { cookie: string } {
  return { cookie: `${SESSION_COOKIE}=${token}` };
}

function waitForSocketClose(
  socket: WebSocket
): Promise<{ code: number; reason: string }> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(
      () => reject(new Error("WebSocket did not close")),
      2_000
    );
    socket.once("close", (code, reason) => {
      clearTimeout(timer);
      resolve({ code, reason: reason.toString() });
    });
  });
}

async function createOwnerSession(
  password = "correct-horse-battery"
): Promise<string> {
  const setup = await context.gateway.app.inject({
    method: "POST",
    url: "/api/setup",
    payload: { token: context.bootstrapToken, password },
  });
  expect(setup.statusCode).toBe(200);
  const token = setup.cookies.find(
    (item) => item.name === SESSION_COOKIE
  )?.value;
  if (!token) throw new Error("setup did not create a session");
  return token;
}

async function createLoginSession(
  password = "correct-horse-battery"
): Promise<string> {
  const login = await context.gateway.app.inject({
    method: "POST",
    url: "/api/login",
    payload: { password },
  });
  expect(login.statusCode).toBe(200);
  const token = login.cookies.find(
    (item) => item.name === SESSION_COOKIE
  )?.value;
  if (!token) throw new Error("login did not create a session");
  return token;
}

beforeEach(async () => {
  const directory = mkdtempSync(path.join(tmpdir(), "gpt-remote-gateway-"));
  const webDistDir = path.join(directory, "web");
  mkdirSync(path.join(webDistDir, "assets"), { recursive: true });
  writeFileSync(
    path.join(webDistDir, "index.html"),
    "<!doctype html><title>GPT Remote Test</title>"
  );
  writeFileSync(path.join(webDistDir, "assets", "app.js"), 'console.log("ok")');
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
  vi.restoreAllMocks();
  await context.gateway.app.close();
  context.database.sqlite.close();
  rmSync(context.directory, { recursive: true, force: true });
});

describe("Gateway health identity", () => {
  it("reports the Supervisor-provided Managed Instance identity", async () => {
    const previous = process.env.GPT_REMOTE_INSTANCE_ID;
    process.env.GPT_REMOTE_INSTANCE_ID = "managed-instance-identity";
    try {
      const response = await context.gateway.app.inject({
        method: "GET",
        url: "/api/health",
      });
      expect(response.statusCode).toBe(200);
      expect(response.json()).toEqual({
        ok: true,
        service: "gpt-remote-gateway",
        instanceId: "managed-instance-identity",
      });
    } finally {
      if (previous === undefined) delete process.env.GPT_REMOTE_INSTANCE_ID;
      else process.env.GPT_REMOTE_INSTANCE_ID = previous;
    }
  });
});

describe("Gateway management boundary", () => {
  it("does not expose Host Agent management routes", async () => {
    for (const url of ["/v1/health", "/v1/app-server"]) {
      const response = await context.gateway.app.inject({ method: "GET", url });
      expect(response.statusCode).toBe(404);
    }
  });
});

describe("Gateway local image relay", () => {
  it("requires an Owner session and serves supported images for known Hosts", async () => {
    const token = await createOwnerSession();
    context.database.db
      .insert(hosts)
      .values({
        id: "host-image",
        name: "Image Host",
        status: "online",
        capabilitiesJson: "[]",
      })
      .run();
    const imagePath = path.join(context.directory, "shot.png");
    const imageBytes = Buffer.from(
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=",
      "base64"
    );
    writeFileSync(imagePath, imageBytes);
    const url = `/api/hosts/host-image/image?path=${encodeURIComponent(imagePath)}`;

    const signedOut = await context.gateway.app.inject({ method: "GET", url });
    expect(signedOut.statusCode).toBe(401);

    const response = await context.gateway.app.inject({
      method: "GET",
      url,
      headers: sessionHeader(token),
    });
    expect(response.statusCode).toBe(200);
    expect(response.headers["content-type"]).toContain("image/png");
    expect(response.headers["x-content-type-options"]).toBe("nosniff");
    expect(response.rawPayload.equals(imageBytes)).toBe(true);

    const unknownHost = await context.gateway.app.inject({
      method: "GET",
      url: `/api/hosts/unknown/image?path=${encodeURIComponent(imagePath)}`,
      headers: sessionHeader(token),
    });
    expect(unknownHost.statusCode).toBe(404);

    const unsupported = path.join(context.directory, "notes.txt");
    writeFileSync(unsupported, "not an image");
    const unsupportedResponse = await context.gateway.app.inject({
      method: "GET",
      url: `/api/hosts/host-image/image?path=${encodeURIComponent(unsupported)}`,
      headers: sessionHeader(token),
    });
    expect(unsupportedResponse.statusCode).toBe(404);
  });

  it("uploads image and file attachments for authenticated Owners", async () => {
    const token = await createOwnerSession();
    context.database.db
      .insert(hosts)
      .values({
        id: "host-upload",
        name: "Upload Host",
        status: "online",
        capabilitiesJson: "[]",
      })
      .run();

    const imageBase64 =
      "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";

    const unauth = await context.gateway.app.inject({
      method: "POST",
      url: "/api/hosts/host-upload/attachments",
      payload: {
        name: "clip.png",
        mimeType: "image/png",
        dataBase64: imageBase64,
      },
    });
    expect(unauth.statusCode).toBe(401);

    const imageUpload = await context.gateway.app.inject({
      method: "POST",
      url: "/api/hosts/host-upload/attachments",
      headers: sessionHeader(token),
      payload: {
        name: "clip.png",
        mimeType: "image/png",
        dataBase64: imageBase64,
      },
    });
    expect(imageUpload.statusCode).toBe(200);
    const uploadedImage = imageUpload.json().attachment as {
      id: string;
      name: string;
      kind: string;
      localPath: string;
      previewUrl: string | null;
    };
    expect(uploadedImage.kind).toBe("image");
    expect(uploadedImage.name).toBe("clip.png");
    expect(uploadedImage.previewUrl).toContain(
      "/api/hosts/host-upload/image?path="
    );

    const preview = await context.gateway.app.inject({
      method: "GET",
      url: uploadedImage.previewUrl!,
      headers: sessionHeader(token),
    });
    expect(preview.statusCode).toBe(200);
    expect(preview.headers["content-type"]).toContain("image/png");

    const fileUpload = await context.gateway.app.inject({
      method: "POST",
      url: "/api/hosts/host-upload/attachments",
      headers: sessionHeader(token),
      payload: {
        name: "notes.txt",
        mimeType: "text/plain",
        dataBase64: Buffer.from("hello world", "utf8").toString("base64"),
      },
    });
    expect(fileUpload.statusCode).toBe(200);
    expect(fileUpload.json().attachment).toMatchObject({
      name: "notes.txt",
      kind: "file",
      previewUrl: null,
    });
  });
});

describe("Gateway owner authentication", () => {
  it("reports signed-out state without an HTTP error", async () => {
    const response = await context.gateway.app.inject({
      method: "GET",
      url: "/api/me",
    });
    expect(response.statusCode).toBe(200);
    expect(response.json()).toEqual({ authenticated: false });
  });

  it("sets up the owner, authenticates the session, and rejects bad passwords", async () => {
    const setup = await context.gateway.app.inject({
      method: "POST",
      url: "/api/setup",
      payload: {
        token: context.bootstrapToken,
        password: "correct-horse-battery",
      },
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
    expect(me.json()).toMatchObject({
      authenticated: true,
      sessionId: expect.any(String),
    });
    expect(me.cookies.some((item) => item.name === SESSION_COOKIE)).toBe(true);

    const hostsWithoutSession = await context.gateway.app.inject({
      method: "GET",
      url: "/api/hosts",
    });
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
    expect(login.cookies.some((item) => item.name === SESSION_COOKIE)).toBe(
      true
    );
  });

  it("serves SPA routes while keeping missing assets as 404", async () => {
    const root = await context.gateway.app.inject({ method: "GET", url: "/" });
    expect(root.statusCode).toBe(200);
    expect(root.body).toContain("GPT Remote Test");

    const route = await context.gateway.app.inject({
      method: "GET",
      url: "/thread/example",
    });
    expect(route.statusCode).toBe(200);
    expect(route.headers["content-type"]).toContain("text/html");
    expect(route.body).toContain("GPT Remote Test");

    const asset = await context.gateway.app.inject({
      method: "GET",
      url: "/assets/app.js",
    });
    expect(asset.statusCode).toBe(200);
    expect(asset.headers["content-type"]).toContain("javascript");

    const missingAsset = await context.gateway.app.inject({
      method: "GET",
      url: "/assets/missing.js",
    });
    expect(missingAsset.statusCode).toBe(404);

    const unknownApi = await context.gateway.app.inject({
      method: "GET",
      url: "/api/missing",
    });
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

  it("logout revokes only the current Device session", async () => {
    const firstDevice = await createOwnerSession();
    const secondDevice = await createLoginSession();

    const logout = await context.gateway.app.inject({
      method: "POST",
      url: "/api/logout",
      headers: sessionHeader(firstDevice),
    });
    expect(logout.statusCode).toBe(200);
    expect(logout.json()).toEqual({ ok: true });

    const firstAfterLogout = await context.gateway.app.inject({
      method: "GET",
      url: "/api/me",
      headers: sessionHeader(firstDevice),
    });
    expect(firstAfterLogout.json()).toEqual({ authenticated: false });

    const firstHostsAfterLogout = await context.gateway.app.inject({
      method: "GET",
      url: "/api/hosts",
      headers: sessionHeader(firstDevice),
    });
    expect(firstHostsAfterLogout.statusCode).toBe(401);
    expect(
      firstHostsAfterLogout.cookies.some((item) => item.name === SESSION_COOKIE)
    ).toBe(false);

    const secondStillActive = await context.gateway.app.inject({
      method: "GET",
      url: "/api/me",
      headers: sessionHeader(secondDevice),
    });
    expect(secondStillActive.json()).toMatchObject({ authenticated: true });
  });

  it("logout-all revokes every Device session while allowing a fresh login", async () => {
    const firstDevice = await createOwnerSession();
    const secondDevice = await createLoginSession();

    const logoutAll = await context.gateway.app.inject({
      method: "POST",
      url: "/api/logout-all",
      headers: sessionHeader(secondDevice),
    });
    expect(logoutAll.statusCode).toBe(200);
    expect(logoutAll.json()).toEqual({ ok: true });

    for (const token of [firstDevice, secondDevice]) {
      const me = await context.gateway.app.inject({
        method: "GET",
        url: "/api/me",
        headers: sessionHeader(token),
      });
      expect(me.json()).toEqual({ authenticated: false });

      const hosts = await context.gateway.app.inject({
        method: "GET",
        url: "/api/hosts",
        headers: sessionHeader(token),
      });
      expect(hosts.statusCode).toBe(401);
      expect(hosts.cookies.some((item) => item.name === SESSION_COOKIE)).toBe(
        false
      );
    }

    const freshDevice = await createLoginSession();
    const freshMe = await context.gateway.app.inject({
      method: "GET",
      url: "/api/me",
      headers: sessionHeader(freshDevice),
    });
    expect(freshMe.json()).toMatchObject({ authenticated: true });
  });

  it("slides the session and refreshes the cookie on normal authenticated HTTP use", async () => {
    const setup = await context.gateway.app.inject({
      method: "POST",
      url: "/api/setup",
      payload: {
        token: context.bootstrapToken,
        password: "correct-horse-battery",
      },
    });
    const token = setup.cookies.find(
      (item) => item.name === SESSION_COOKIE
    )?.value;
    if (!token) throw new Error("setup did not create a session");
    const initialExpiresAt = setup.json<{ expiresAt: number }>().expiresAt;
    const createdAt = initialExpiresAt - context.config.sessionDays * DAY_MS;
    const activeAt = createdAt + 10 * DAY_MS;
    vi.spyOn(Date, "now").mockReturnValue(activeAt);

    const hosts = await context.gateway.app.inject({
      method: "GET",
      url: "/api/hosts",
      headers: sessionHeader(token),
    });
    expect(hosts.statusCode).toBe(200);
    const refreshedCookie = hosts.cookies.find(
      (item) => item.name === SESSION_COOKIE
    );
    expect(refreshedCookie?.maxAge).toBe(
      context.config.sessionDays * 24 * 60 * 60
    );

    const laterMe = await context.gateway.app.inject({
      method: "GET",
      url: "/api/me",
      headers: sessionHeader(token),
    });
    expect(laterMe.json()).toMatchObject({
      authenticated: true,
      expiresAt: activeAt + context.config.sessionDays * DAY_MS,
    });
  });

  it("closes an open browser WebSocket when its session is logged out", async () => {
    const token = await createOwnerSession();
    await context.gateway.app.ready();
    const socket = await context.gateway.app.injectWS("/ws/browser", {
      headers: sessionHeader(token),
    });
    const closed = waitForSocketClose(socket);

    const logout = await context.gateway.app.inject({
      method: "POST",
      url: "/api/logout",
      headers: sessionHeader(token),
    });
    expect(logout.statusCode).toBe(200);

    await expect(closed).resolves.toEqual({
      code: 1008,
      reason: "Session is no longer active",
    });
  });

  it("rejects an expired session without renewing it", async () => {
    const setup = await context.gateway.app.inject({
      method: "POST",
      url: "/api/setup",
      payload: {
        token: context.bootstrapToken,
        password: "correct-horse-battery",
      },
    });
    const token = setup.cookies.find(
      (item) => item.name === SESSION_COOKIE
    )?.value;
    if (!token) throw new Error("setup did not create a session");
    const expiresAt = setup.json<{ expiresAt: number }>().expiresAt;
    const clock = vi.spyOn(Date, "now").mockReturnValue(expiresAt);

    const expiredMe = await context.gateway.app.inject({
      method: "GET",
      url: "/api/me",
      headers: sessionHeader(token),
    });
    expect(expiredMe.json()).toEqual({ authenticated: false });
    expect(expiredMe.cookies.some((item) => item.name === SESSION_COOKIE)).toBe(
      false
    );

    const expiredHosts = await context.gateway.app.inject({
      method: "GET",
      url: "/api/hosts",
      headers: sessionHeader(token),
    });
    expect(expiredHosts.statusCode).toBe(401);
    expect(
      expiredHosts.cookies.some((item) => item.name === SESSION_COOKIE)
    ).toBe(false);

    clock.mockReturnValue(expiresAt + DAY_MS);
    const stillExpired = await context.gateway.app.inject({
      method: "GET",
      url: "/api/me",
      headers: sessionHeader(token),
    });
    expect(stillExpired.json()).toEqual({ authenticated: false });
    expect(
      stillExpired.cookies.some((item) => item.name === SESSION_COOKIE)
    ).toBe(false);
  });
});
