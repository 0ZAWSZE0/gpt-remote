// @vitest-environment jsdom
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { ThreadPage } from "./thread-page";

const requestMock = vi.fn();

vi.mock("@tanstack/react-router", () => ({
  useNavigate: () => vi.fn(),
  useParams: () => ({ threadId: "01a22773-fb2d-75e0-9517-1e4650401910" }),
}));

vi.mock("./workspace-context", () => ({
  useWorkspace: () => ({
    selectedHostId: "host-1",
    selectedHost: {
      id: "host-1",
      name: "Local Host",
      status: "online",
      capabilities: [],
      projects: [],
    },
    models: [
      {
        id: "deepseek-flash",
        displayName: "deepseek-flash",
        defaultReasoningEffort: "high",
        supportedReasoningEfforts: [{ reasoningEffort: "high" }],
      },
    ],
    projects: [
      { id: "proj-1", name: "gpt-remote", roots: ["D:\\code\\gpt-remote"] },
    ],
    openSidebar: vi.fn(),
    refreshThreads: vi.fn(async () => undefined),
  }),
}));

vi.mock("./gateway-context", () => ({
  useGateway: () => ({
    request: requestMock,
    notifications: [],
    serverRequests: [],
    leases: {},
    respondToServerRequest: vi.fn(),
    connectionState: "connected",
  }),
}));

beforeAll(() => {
  if (typeof globalThis.ResizeObserver === "undefined") {
    globalThis.ResizeObserver = class {
      observe() {}
      unobserve() {}
      disconnect() {}
    };
  }
  if (!Element.prototype.scrollIntoView) {
    Element.prototype.scrollIntoView = vi.fn();
  }
  if (!Element.prototype.getAnimations) {
    Element.prototype.getAnimations = () => [];
  }
});

afterEach(() => {
  cleanup();
  requestMock.mockReset();
});

function renderThreadPage() {
  const queryClient = new QueryClient({
    defaultOptions: {
      queries: { retry: false },
    },
  });
  return render(
    <QueryClientProvider client={queryClient}>
      <ThreadPage />
    </QueryClientProvider>
  );
}

const sampleThread = {
  id: "01a22773-fb2d-75e0-9517-1e4650401910",
  name: "回复用户问候",
  cwd: "D:\\code\\gpt-remote",
  projectId: "proj-1",
  model: "deepseek-flash",
  reasoningEffort: "high",
  turns: [
    {
      id: "turn-1",
      status: "completed",
      items: [
        {
          type: "userMessage",
          id: "u1",
          content: [{ type: "text", text: "你好" }],
        },
        { type: "agentMessage", id: "a1", text: "你好！有什么需要帮忙的吗？" },
      ],
    },
  ],
};

describe("ThreadPage", () => {
  it("enters read-only mode when thread/resume reports an active writer", async () => {
    requestMock.mockImplementation(async (_hostId: string, method: string) => {
      if (method === "thread/resume") {
        throw new Error(
          "-32600: thread 01a22773-fb2d-75e0-9517-1e4650401910 already has an active writer"
        );
      }
      if (method === "thread/read") {
        return { thread: sampleThread };
      }
      throw new Error(`Unexpected method: ${method}`);
    });

    renderThreadPage();

    await screen.findByText("你好！有什么需要帮忙的吗？");
    const sendButton = screen.getByRole("button", {
      name: "发送消息",
    }) as HTMLButtonElement;
    expect(sendButton.disabled).toBe(true);
    expect(screen.getByText(/其他 Codex 客户端/)).toBeTruthy();
  });

  it("resumes and retries turn/start once when app-server reports thread not found", async () => {
    let resumeCount = 0;
    let turnStartCount = 0;
    requestMock.mockImplementation(async (_hostId: string, method: string) => {
      if (method === "thread/resume") {
        resumeCount += 1;
        return { thread: sampleThread };
      }
      if (method === "turn/start") {
        turnStartCount += 1;
        if (turnStartCount === 1) {
          throw new Error(
            "-32600: thread not found: 01a22773-fb2d-75e0-9517-1e4650401910"
          );
        }
        return { turn: { id: "turn-2", status: "inProgress" } };
      }
      throw new Error(`Unexpected method: ${method}`);
    });

    renderThreadPage();

    await screen.findByText("你好！有什么需要帮忙的吗？");
    const textbox = screen.getByRole("textbox", { name: "给 Codex 发消息" });
    fireEvent.input(textbox, { target: { value: "你好" } });
    fireEvent.change(textbox, { target: { value: "你好" } });
    fireEvent.keyDown(textbox, { key: "Enter" });

    await waitFor(() => {
      expect(turnStartCount).toBe(2);
    });
    expect(resumeCount).toBeGreaterThanOrEqual(2);
    expect(screen.queryByText(/-32600: thread not found/)).toBeNull();
  });

  it("displays a reasonable elapsed time in seconds while a turn is processing", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const runningThread = {
        ...sampleThread,
        turns: [
          ...sampleThread.turns,
          {
            id: "turn-2",
            status: "inProgress",
            startedAt: Math.floor(Date.now() / 1000),
            items: [
              {
                type: "userMessage",
                id: "u2",
                content: [{ type: "text", text: "你好”" }],
              },
            ],
          },
        ],
      };

      requestMock.mockImplementation(
        async (_hostId: string, method: string) => {
          if (method === "thread/resume") {
            return { thread: runningThread };
          }
          throw new Error(`Unexpected method: ${method}`);
        }
      );

      renderThreadPage();

      await screen.findByText("正在处理…");
      await vi.advanceTimersByTimeAsync(2000);

      const elapsedEl = screen.getByText(/^\d+s$/);
      const seconds = Number.parseInt(elapsedEl.textContent ?? "", 10);
      expect(seconds).toBeGreaterThanOrEqual(1);
      expect(seconds).toBeLessThan(10);
    } finally {
      vi.useRealTimers();
    }
  });
});
