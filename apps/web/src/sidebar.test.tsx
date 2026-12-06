// @vitest-environment jsdom
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Sidebar } from "./sidebar";
import type { NotificationEvent } from "./realtime";
import type { ThreadRecord } from "./types";

let mockNotifications: NotificationEvent[] = [];
const mockThreads: ThreadRecord[] = [];
const requestMock = vi.fn(async () => ({}));
const refreshThreadsMock = vi.fn(async () => undefined);
const navigateMock = vi.fn();

vi.mock("@tanstack/react-router", () => ({
  useNavigate: () => navigateMock,
  useRouterState: ({
    select,
  }: {
    select: (s: { location: { pathname: string } }) => string;
  }) => select({ location: { pathname: "/thread/thread-1" } }),
}));

vi.mock("./auth-context", () => ({
  useAuth: () => ({ logout: vi.fn() }),
}));

vi.mock("./gateway-context", () => ({
  useGateway: () => ({
    connectionState: "connected",
    notifications: mockNotifications,
    request: requestMock,
  }),
}));

vi.mock("./workspace-context", () => ({
  useWorkspace: () => ({
    hosts: [
      {
        id: "host-1",
        name: "Local Host",
        status: "online",
        capabilities: [],
        projects: [],
      },
    ],
    selectedHostId: "host-1",
    selectedHost: {
      id: "host-1",
      name: "Local Host",
      status: "online",
      capabilities: [],
      projects: [],
    },
    setSelectedHostId: vi.fn(),
    projects: [
      {
        id: "proj-1",
        name: "gpt-remote",
        roots: [{ path: "D:\\code\\gpt-remote" }],
        createdAt: 1,
        updatedAt: 1,
        recencyAt: 1,
      },
    ],
    threads: mockThreads,
    refreshThreads: refreshThreadsMock,
    sidebarOpen: true,
    closeSidebar: vi.fn(),
  }),
}));

afterEach(() => {
  cleanup();
  mockNotifications = [];
  mockThreads.length = 0;
  window.localStorage.clear();
  requestMock.mockClear();
  refreshThreadsMock.mockClear();
  navigateMock.mockClear();
});

describe("Sidebar", () => {
  it("renders a coss ui Spinner on the right of processing threads and relative time on idle threads", () => {
    const nowSec = Math.floor(Date.now() / 1000);
    mockThreads.push(
      {
        id: "thread-1",
        name: "你好",
        preview: "你好",
        projectId: "proj-1",
        cwd: "D:\\code\\gpt-remote",
        model: "deepseek-flash",
        reasoningEffort: "high",
        status: { type: "active" },
        createdAt: nowSec - 60,
        updatedAt: nowSec - 5,
        recencyAt: nowSec - 5,
      },
      {
        id: "thread-2",
        name: "已完成会话",
        preview: "已完成会话",
        projectId: "proj-1",
        cwd: "D:\\code\\gpt-remote",
        model: "deepseek-flash",
        reasoningEffort: "high",
        status: "idle",
        createdAt: nowSec - 120,
        updatedAt: nowSec - 60,
        recencyAt: nowSec - 60,
      }
    );

    render(<Sidebar />);

    const spinners = screen.getAllByRole("status", { name: "正在处理" });
    expect(spinners.length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText("1 分钟前").length).toBeGreaterThanOrEqual(1);
  });

  it("toggles the thread Spinner in real time from turn/started and turn/completed notifications", () => {
    const nowSec = Math.floor(Date.now() / 1000);
    mockThreads.push({
      id: "thread-1",
      name: "实时会话",
      preview: "实时会话",
      projectId: "proj-1",
      cwd: "D:\\code\\gpt-remote",
      model: "deepseek-flash",
      reasoningEffort: "high",
      status: "idle",
      createdAt: nowSec - 60,
      updatedAt: nowSec - 5,
      recencyAt: nowSec - 5,
    });
    mockNotifications.push({
      hostId: "host-1",
      method: "turn/started",
      params: { threadId: "thread-1", turn: { id: "turn-1" } },
      seq: 1,
      receivedAt: Date.now(),
    });

    const { rerender } = render(<Sidebar />);
    expect(
      screen.getAllByRole("status", { name: "正在处理" }).length
    ).toBeGreaterThanOrEqual(1);

    mockNotifications = [
      ...mockNotifications,
      {
        hostId: "host-1",
        method: "turn/completed",
        params: {
          threadId: "thread-1",
          turn: { id: "turn-1", status: "completed" },
        },
        seq: 2,
        receivedAt: Date.now(),
      },
    ];
    rerender(<Sidebar />);
    expect(screen.queryByRole("status", { name: "正在处理" })).toBeNull();
  });

  it("moves a pinned thread into a dedicated 置顶 section above 项目 and archives a thread via thread/archive", async () => {
    const nowSec = Math.floor(Date.now() / 1000);
    mockThreads.push(
      {
        id: "thread-1",
        name: "较新会话",
        preview: "较新会话",
        projectId: "proj-1",
        cwd: "D:\\code\\gpt-remote",
        model: "deepseek-flash",
        reasoningEffort: "high",
        status: "idle",
        createdAt: nowSec - 60,
        updatedAt: nowSec - 10,
        recencyAt: nowSec - 10,
      },
      {
        id: "thread-2",
        name: "较旧会话",
        preview: "较旧会话",
        projectId: "proj-1",
        cwd: "D:\\code\\gpt-remote",
        model: "deepseek-flash",
        reasoningEffort: "high",
        status: "idle",
        createdAt: nowSec - 300,
        updatedAt: nowSec - 120,
        recencyAt: nowSec - 120,
      }
    );

    const { container } = render(<Sidebar />);

    const getProjectOrder = () =>
      [
        ...container.querySelectorAll(".project-child-list .thread-row-title"),
      ].map((el) => el.textContent);
    const getPinnedOrder = () =>
      [
        ...container.querySelectorAll(".pinned-thread-list .thread-row-title"),
      ].map((el) => el.textContent);

    expect(getPinnedOrder()).toEqual([]);
    expect(getProjectOrder()).toEqual(["较新会话", "较旧会话"]);

    const pinButtons = screen.getAllByRole("button", { name: "置顶会话" });
    fireEvent.click(pinButtons[1]!);

    expect(screen.getByRole("button", { name: "置顶" })).toBeTruthy();
    expect(getPinnedOrder()).toEqual(["较旧会话"]);
    expect(getProjectOrder()).toEqual(["较新会话"]);
    expect(window.localStorage.getItem("gpt-remote.pinnedThreads")).toContain(
      "thread-2"
    );

    // Archive the active thread ("较新会话" in project list).
    const archiveButtons = screen.getAllByRole("button", { name: "归档会话" });
    fireEvent.click(archiveButtons[1]!);

    await waitFor(() => {
      expect(requestMock).toHaveBeenCalledWith("host-1", "thread/archive", {
        threadId: "thread-1",
      });
    });
    expect(refreshThreadsMock).toHaveBeenCalledTimes(1);
    expect(navigateMock).toHaveBeenCalledWith({ to: "/" });

    // Unpin "较旧会话" returns it to its project list.
    fireEvent.click(screen.getByRole("button", { name: "取消置顶" }));
    expect(getPinnedOrder()).toEqual([]);
    expect(getProjectOrder()).toEqual(["较新会话", "较旧会话"]);
  });
});
