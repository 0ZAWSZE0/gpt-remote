import fs from "node:fs";
import path from "node:path";
import Fastify, {
  type FastifyInstance,
  type FastifyReply,
  type FastifyRequest,
} from "fastify";
import cookie from "@fastify/cookie";
import rateLimit from "@fastify/rate-limit";
import websocket from "@fastify/websocket";
import fastifyStatic from "@fastify/static";
import { z } from "zod";
import type { GatewayConfig } from "./config.js";
import type { DatabaseContext } from "./db/index.js";
import { ownerExists } from "./db/index.js";
import {
  SESSION_COOKIE,
  authenticateSession,
  bootstrapTokenMatches,
  clearBootstrapToken,
  createSession,
  ensureBootstrapToken,
  isSessionActive,
  revokeAllSessions,
  revokeSession,
  setOwnerPassword,
  verifyOwnerPassword,
} from "./auth.js";
import { HostRegistry } from "./hosts.js";
import { inspectLocalImage } from "./local-images.js";
import { saveHostAttachment } from "./attachments.js";

const setupSchema = z.object({
  token: z.string().min(16),
  password: z.string().min(8).max(256),
});

const loginSchema = z.object({
  password: z.string().min(1).max(256),
});

const enrollSchema = z.object({
  code: z.string().min(4).max(64),
});

const attachmentUploadSchema = z.object({
  name: z.string().min(1).max(255),
  mimeType: z.string().max(255).optional(),
  dataBase64: z.string().min(1),
});

function deviceLabel(userAgent: string | undefined): string {
  if (!userAgent) return "Unknown device";
  if (/iPhone/i.test(userAgent)) return "iPhone";
  if (/iPad/i.test(userAgent)) return "iPad";
  if (/Android/i.test(userAgent)) return "Android device";
  if (/Edg\//i.test(userAgent)) return "Edge browser";
  if (/Chrome\//i.test(userAgent)) return "Chrome browser";
  if (/Firefox\//i.test(userAgent)) return "Firefox browser";
  if (/Safari\//i.test(userAgent)) return "Safari browser";
  return "Browser";
}

function cookieOptions(config: GatewayConfig): {
  path: string;
  httpOnly: boolean;
  sameSite: "lax";
  secure: boolean;
  maxAge: number;
} {
  return {
    path: "/",
    httpOnly: true,
    sameSite: "lax",
    secure: false,
    maxAge: Math.floor(config.sessionDays * 24 * 60 * 60),
  };
}

function originAllowed(request: FastifyRequest): boolean {
  const origin = request.headers.origin;
  if (!origin) return true;
  try {
    const parsed = new URL(origin);
    if (parsed.host === request.headers.host) return true;
    if (parsed.hostname === "localhost" || parsed.hostname === "127.0.0.1")
      return true;
    return false;
  } catch {
    return false;
  }
}

function sessionFromRequest(
  request: FastifyRequest,
  config: GatewayConfig,
  database: DatabaseContext
) {
  const token = request.cookies[SESSION_COOKIE];
  return authenticateSession(database.db, config, token);
}

function requireSession(
  request: FastifyRequest,
  reply: FastifyReply,
  config: GatewayConfig,
  database: DatabaseContext
) {
  const session = sessionFromRequest(request, config, database);
  if (!session) return null;
  const token = request.cookies[SESSION_COOKIE];
  if (token) reply.setCookie(SESSION_COOKIE, token, cookieOptions(config));
  return session;
}

export interface BuiltGateway {
  app: FastifyInstance;
  registry: HostRegistry;
}

export async function buildGateway(
  config: GatewayConfig,
  database: DatabaseContext,
  options: { logger?: boolean } = {}
): Promise<BuiltGateway> {
  const app = Fastify({
    logger: options.logger ?? true,
    bodyLimit: 52 * 1024 * 1024,
  });
  const registry = new HostRegistry(database, {
    isSessionActive: (sessionId) => isSessionActive(database.db, sessionId),
  });
  const cookieConfig = cookieOptions(config);

  await app.register(cookie);
  await app.register(rateLimit, { global: false });
  await app.register(websocket);

  app.addHook("onRequest", async (request, reply) => {
    if (
      request.method === "GET" ||
      request.method === "HEAD" ||
      request.method === "OPTIONS"
    )
      return;
    if (!originAllowed(request)) {
      await reply.code(403).send({ error: "Origin rejected" });
    }
  });

  app.get("/api/health", async () => ({
    ok: true,
    service: "gpt-remote-gateway",
    instanceId: process.env.GPT_REMOTE_INSTANCE_ID ?? null,
  }));

  app.get("/api/setup/status", async () => {
    const token = ensureBootstrapToken(config, database.db);
    return {
      configured: ownerExists(database.db),
      bootstrapAvailable: Boolean(token),
    };
  });

  app.post(
    "/api/setup",
    {
      config: {
        rateLimit: { max: 5, timeWindow: "1 minute" },
      },
    },
    async (request, reply) => {
      if (ownerExists(database.db)) {
        return reply.code(409).send({ error: "Owner is already configured" });
      }
      const parsed = setupSchema.safeParse(request.body);
      if (!parsed.success)
        return reply.code(400).send({ error: "Invalid setup payload" });
      if (!bootstrapTokenMatches(config, parsed.data.token)) {
        return reply.code(403).send({ error: "Bootstrap token is invalid" });
      }
      await setOwnerPassword(database.db, config, parsed.data.password);
      revokeAllSessions(database.db);
      clearBootstrapToken(config);
      const session = createSession(database.db, config);
      reply.setCookie(SESSION_COOKIE, session.token, cookieConfig);
      return { ok: true, expiresAt: session.identity.expiresAt };
    }
  );

  app.post(
    "/api/login",
    {
      config: {
        rateLimit: { max: 8, timeWindow: "1 minute" },
      },
    },
    async (request, reply) => {
      if (!ownerExists(database.db)) {
        return reply.code(409).send({ error: "Owner is not configured" });
      }
      const parsed = loginSchema.safeParse(request.body);
      if (!parsed.success)
        return reply.code(400).send({ error: "Invalid login payload" });
      if (
        !(await verifyOwnerPassword(database.db, config, parsed.data.password))
      ) {
        return reply.code(401).send({ error: "Invalid password" });
      }
      const session = createSession(database.db, config);
      reply.setCookie(SESSION_COOKIE, session.token, cookieConfig);
      return { ok: true, expiresAt: session.identity.expiresAt };
    }
  );

  app.get("/api/me", async (request, reply) => {
    const session = sessionFromRequest(request, config, database);
    // A signed-out browser is an expected state, not an API failure. Returning
    // 200 here keeps the login screen free of noisy console errors.
    if (!session) return { authenticated: false as const };
    // Session expiry is sliding on the server, so refresh the browser cookie too.
    const token = request.cookies[SESSION_COOKIE];
    if (token) reply.setCookie(SESSION_COOKIE, token, cookieConfig);
    return {
      authenticated: true,
      sessionId: session.sessionId,
      expiresAt: session.expiresAt,
    };
  });

  app.post("/api/logout", async (request, reply) => {
    const session = sessionFromRequest(request, config, database);
    if (session) {
      revokeSession(database.db, session.sessionId);
      registry.disconnectBrowserSession(session.sessionId);
    }
    reply.clearCookie(SESSION_COOKIE, { path: "/" });
    return { ok: true };
  });

  app.post("/api/logout-all", async (request, reply) => {
    const session = sessionFromRequest(request, config, database);
    if (!session)
      return reply.code(401).send({ error: "Authentication required" });
    revokeAllSessions(database.db);
    registry.disconnectAllBrowserSessions();
    reply.clearCookie(SESSION_COOKIE, { path: "/" });
    return { ok: true };
  });

  app.get("/api/hosts", async (request, reply) => {
    if (!requireSession(request, reply, config, database)) {
      return reply.code(401).send({ error: "Authentication required" });
    }
    return { hosts: registry.listHostSummaries() };
  });

  app.post("/api/hosts/enroll", async (request, reply) => {
    if (!requireSession(request, reply, config, database)) {
      return reply.code(401).send({ error: "Authentication required" });
    }
    const parsed = enrollSchema.safeParse(request.body);
    if (!parsed.success)
      return reply.code(400).send({ error: "Invalid enrollment code" });
    try {
      return { host: registry.approveEnrollment(parsed.data.code) };
    } catch (error) {
      return reply.code(400).send({
        error: error instanceof Error ? error.message : "Enrollment failed",
      });
    }
  });

  app.get<{ Params: { hostId: string } }>(
    "/api/hosts/:hostId/threads",
    async (request, reply) => {
      if (!requireSession(request, reply, config, database)) {
        return reply.code(401).send({ error: "Authentication required" });
      }
      return { threads: registry.cachedThreads(request.params.hostId) };
    }
  );

  app.get<{
    Params: { hostId: string };
    Querystring: { path?: string };
  }>("/api/hosts/:hostId/image", async (request, reply) => {
    if (!requireSession(request, reply, config, database)) {
      return reply.code(401).send({ error: "Authentication required" });
    }
    if (!registry.hasHost(request.params.hostId)) {
      return reply.code(404).send({ error: "Host not found" });
    }
    const image = await inspectLocalImage(request.query.path ?? "");
    if (!image) {
      return reply.code(404).send({ error: "Image not found" });
    }
    return reply
      .type(image.mimeType)
      .header("Cache-Control", "private, max-age=60")
      .header("Content-Length", String(image.size))
      .header("X-Content-Type-Options", "nosniff")
      .send(fs.createReadStream(image.realPath));
  });

  app.post<{
    Params: { hostId: string };
  }>(
    "/api/hosts/:hostId/attachments",
    { bodyLimit: 36 * 1024 * 1024 },
    async (request, reply) => {
      if (!requireSession(request, reply, config, database)) {
        return reply.code(401).send({ error: "Authentication required" });
      }
      if (!registry.hasHost(request.params.hostId)) {
        return reply.code(404).send({ error: "Host not found" });
      }
      const parsed = attachmentUploadSchema.safeParse(request.body);
      if (!parsed.success) {
        return reply.code(400).send({ error: "Invalid attachment payload" });
      }
      try {
        const attachment = await saveHostAttachment({
          hostId: request.params.hostId,
          name: parsed.data.name,
          mimeType: parsed.data.mimeType,
          dataBase64: parsed.data.dataBase64,
        });
        return { attachment };
      } catch (error) {
        return reply.code(400).send({
          error:
            error instanceof Error
              ? error.message
              : "Failed to save attachment",
        });
      }
    }
  );

  app.get("/ws/browser", { websocket: true }, (socket, request) => {
    const session = sessionFromRequest(request, config, database);
    if (!session) {
      socket.close(1008, "Authentication required");
      return;
    }
    if (!originAllowed(request)) {
      socket.close(1008, "Origin rejected");
      return;
    }
    registry.registerBrowser(
      socket,
      session.sessionId,
      deviceLabel(request.headers["user-agent"])
    );
  });

  app.get("/ws/host", { websocket: true }, (socket) => {
    registry.acceptHost(socket);
  });

  const webIndex = path.join(config.webDistDir, "index.html");
  if (fs.existsSync(config.webDistDir)) {
    await app.register(fastifyStatic, {
      root: config.webDistDir,
      wildcard: true,
      index: false,
    });
  }

  if (fs.existsSync(webIndex)) {
    app.get("/", async (_request, reply) =>
      reply.type("text/html").send(fs.createReadStream(webIndex))
    );
  }
  app.setNotFoundHandler(async (request, reply) => {
    const pathname = new URL(request.url, "http://gateway.local").pathname;
    const isAsset =
      pathname.startsWith("/assets/") || path.extname(pathname) !== "";
    const isProtocolPath =
      pathname.startsWith("/api/") ||
      pathname.startsWith("/ws/") ||
      pathname === "/v1" ||
      pathname.startsWith("/v1/");
    if (
      request.method === "GET" &&
      !isProtocolPath &&
      !isAsset &&
      fs.existsSync(webIndex)
    ) {
      return reply.type("text/html").send(fs.createReadStream(webIndex));
    }
    return reply.code(404).send({ error: "Not found" });
  });

  return { app, registry };
}
