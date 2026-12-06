import type { Page, Route, WebSocketRoute } from "@playwright/test";
import { FIXTURE, FIXTURE_NOW } from "./fixture-data";

type AuthState = {
  authenticated: boolean;
  configured: boolean;
};

export interface ControlPlaneFixture {
  connectionCount(): number;
  setAuthState(state: Partial<AuthState>): void;
  emitAgentDelta(delta: string): void;
  completeTurn(): void;
  requestApproval(): void;
  approvalResponses(): Array<Record<string, unknown>>;
  unexpectedRequests(): string[];
  dispose(): Promise<void>;
}

async function fulfillJson(route: Route, body: unknown): Promise<void> {
  await route.fulfill({
    status: 200,
    contentType: "application/json",
    body: JSON.stringify(body),
  });
}

export async function installControlPlaneFixture(
  page: Page
): Promise<ControlPlaneFixture> {
  const auth: AuthState = { authenticated: true, configured: true };
  const sockets = new Set<WebSocketRoute>();
  let connections = 0;
  let sequence = 0;
  let activeSocket: WebSocketRoute | null = null;
  let activeTurnId: string | null = null;
  let streamedText = "";
  const responses: Array<Record<string, unknown>> = [];
  const unexpected: string[] = [];

  await page.route(/\/api\//, async (route) => {
    const requestUrl = new URL(route.request().url());
    const method = route.request().method();

    if (method === "GET" && requestUrl.pathname === "/api/setup/status") {
      await fulfillJson(route, {
        configured: auth.configured,
        bootstrapAvailable: !auth.configured,
      });
      return;
    }

    if (method === "GET" && requestUrl.pathname === "/api/me") {
      await fulfillJson(
        route,
        auth.authenticated ? FIXTURE.owner : { authenticated: false }
      );
      return;
    }

    const cachedThreadsMatch = requestUrl.pathname.match(
      /^\/api\/hosts\/([^/]+)\/threads$/
    );
    if (method === "GET" && cachedThreadsMatch) {
      const hostId = decodeURIComponent(cachedThreadsMatch[1]!);
      await fulfillJson(route, {
        threads: FIXTURE.threads.map((thread) => ({
          hostId,
          threadId: thread.id,
          projectId: thread.projectId,
          title: thread.name ?? thread.preview,
          preview: thread.preview,
          status: thread.status,
          updatedAt: thread.updatedAt,
          cachedAt: thread.updatedAt,
        })),
      });
      return;
    }

    unexpected.push(`${method} ${requestUrl.pathname}`);
    await route.fulfill({
      status: 500,
      contentType: "application/json",
      body: JSON.stringify({
        error: `Unexpected fixture request: ${method} ${requestUrl.pathname}`,
      }),
    });
  });

  await page.routeWebSocket(/\/ws\/browser$/, (socket) => {
    connections += 1;
    sockets.add(socket);

    activeSocket = socket;
    const send = (message: unknown) => socket.send(JSON.stringify(message));
    const notify = (method: string, params: Record<string, unknown>) => {
      sequence += 1;
      send({
        type: "notification",
        hostId: FIXTURE.host.id,
        method,
        params,
        seq: sequence,
      });
    };

    send({
      type: "ready",
      connectionId: "fixture-connection-001",
      hosts: [FIXTURE.host],
    });

    socket.onMessage((rawMessage) => {
      const message = JSON.parse(
        typeof rawMessage === "string"
          ? rawMessage
          : rawMessage.toString("utf8")
      ) as Record<string, unknown>;

      if (message.type === "subscribe") {
        return;
      }

      if (message.type === "ping") {
        send({ type: "pong", nonce: message.nonce });
        return;
      }

      if (message.type === "server.response") {
        const response: Record<string, unknown> = { id: String(message.id) };
        if ("result" in message) response.result = message.result;
        if ("error" in message) response.error = message.error;
        responses.push(response);
        send({
          type: "server.request.resolved",
          hostId: FIXTURE.host.id,
          id: String(message.id),
        });
        return;
      }

      if (message.type !== "rpc") {
        unexpected.push(`ws ${String(message.type)}`);
        return;
      }

      const id = String(message.id);
      const rpcMethod = String(message.method);
      let result: unknown;

      if (rpcMethod === "project/list") {
        result = { data: FIXTURE.projects, nextCursor: null };
      } else if (rpcMethod === "model/list") {
        result = { data: FIXTURE.models, nextCursor: null };
      } else if (rpcMethod === "thread/list") {
        result = { data: FIXTURE.threads, nextCursor: null };
      } else if (rpcMethod === "turn/start") {
        const params = message.params as
          | {
              threadId?: string;
              input?: Array<{ text?: string }>;
            }
          | undefined;
        const threadId = params?.threadId ?? FIXTURE.thread.id;
        const prompt =
          params?.input?.map((input) => input.text ?? "").join("") ?? "";
        activeTurnId = "turn-fixture-stream";
        streamedText = "";
        const turn = {
          id: activeTurnId,
          status: "inProgress",
          error: null,
          startedAt: FIXTURE_NOW,
          items: [
            {
              id: "item-stream-user",
              type: "userMessage",
              content: [{ type: "text", text: prompt }],
            },
          ],
        };
        send({ type: "rpc.response", id, result: { turn } });
        notify("turn/started", {
          threadId,
          turn: { id: activeTurnId, status: "inProgress" },
        });
        return;
      } else if (rpcMethod === "thread/read" || rpcMethod === "thread/resume") {
        const params = message.params as { threadId?: string } | undefined;
        const thread = FIXTURE.threads.find(
          (candidate) => candidate.id === params?.threadId
        );
        if (!thread) {
          send({
            type: "rpc.response",
            id,
            error: {
              code: -32004,
              message: `Unknown fixture Thread: ${String(params?.threadId)}`,
            },
          });
          return;
        }
        result = {
          thread,
          model: thread.model ?? "gpt-5-codex",
          approvalPolicy: "on-request",
          approvalsReviewer: "user",
          sandbox: {
            type: "workspaceWrite",
            writableRoots: [],
            networkAccess: false,
            excludeTmpdirEnvVar: false,
            excludeSlashTmp: false,
          },
          reasoningEffort: thread.reasoningEffort ?? "high",
        };
      } else {
        unexpected.push(`rpc ${rpcMethod}`);
        send({
          type: "rpc.response",
          id,
          error: {
            code: -32601,
            message: `Unexpected fixture RPC: ${rpcMethod}`,
          },
        });
        return;
      }

      send({ type: "rpc.response", id, result });
    });
  });

  return {
    connectionCount: () => connections,
    setAuthState(state: Partial<AuthState>) {
      Object.assign(auth, state);
    },
    emitAgentDelta(delta: string) {
      if (!activeSocket || !activeTurnId) {
        throw new Error(
          "Cannot emit a stream delta without an active fixture Turn"
        );
      }
      streamedText += delta;
      sequence += 1;
      activeSocket.send(
        JSON.stringify({
          type: "notification",
          hostId: FIXTURE.host.id,
          method: "item/agentMessage/delta",
          params: {
            threadId: FIXTURE.thread.id,
            turnId: activeTurnId,
            itemId: "item-stream-assistant",
            delta,
          },
          seq: sequence,
        })
      );
    },
    requestApproval() {
      if (!activeSocket)
        throw new Error(
          "Cannot request approval before the fixture WebSocket connects"
        );
      activeSocket.send(
        JSON.stringify({
          type: "server.request",
          hostId: FIXTURE.host.id,
          id: "approval-fixture-001",
          method: "item/commandExecution/requestApproval",
          params: {
            threadId: FIXTURE.thread.id,
            turnId: activeTurnId ?? "turn-fixture-complete",
            command: "pnpm test:e2e",
            reason: "Verify the hermetic browser suite.",
          },
        })
      );
    },
    approvalResponses: () => responses.map((response) => ({ ...response })),
    completeTurn() {
      if (!activeSocket || !activeTurnId) {
        throw new Error("Cannot complete a fixture Turn before it starts");
      }
      const completedTurnId = activeTurnId;
      activeTurnId = null;
      sequence += 1;
      activeSocket.send(
        JSON.stringify({
          type: "notification",
          hostId: FIXTURE.host.id,
          method: "turn/completed",
          params: {
            threadId: FIXTURE.thread.id,
            turn: {
              id: completedTurnId,
              status: "completed",
              error: null,
              completedAt: FIXTURE_NOW,
              items: [
                {
                  id: "item-stream-assistant",
                  type: "agentMessage",
                  text: streamedText,
                },
              ],
            },
          },
          seq: sequence,
        })
      );
    },
    unexpectedRequests: () => [...unexpected],
    async dispose() {
      for (const socket of sockets) {
        await socket.close({ code: 1000, reason: "fixture teardown" });
      }
      sockets.clear();
      activeSocket = null;
    },
  };
}
