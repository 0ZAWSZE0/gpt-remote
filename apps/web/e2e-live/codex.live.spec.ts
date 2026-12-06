import { expect, test, type Page } from "@playwright/test";
import { writeFileSync } from "node:fs";

interface ObservedFrame {
  order: number;
  observedAt: number;
  method: string | null;
  threadId: string | null;
  turnId: string | null;
  delta: string | null;
  rpcThreadId: string | null;
}

interface ToastObservation {
  at: number;
  text: string;
}

const TOAST_RENDER_TOLERANCE_MS = 500;

type LiveToastWindow = Window & {
  __gptRemoteLiveCompletionToasts?: ToastObservation[];
};

function requiredEnvironment(name: string): string {
  const value = process.env[name]?.trim();
  if (!value) throw new Error(`${name} is required`);
  return value;
}

async function selectOnlineHost(page: Page, hostName: string): Promise<void> {
  await expect(page.locator(".host-picker")).toBeVisible();
  await expect(page.locator(".connection-line")).toContainText(
    "Gateway connected"
  );
  const selectedHostName = (
    await page.locator(".host-picker-copy strong").textContent()
  )?.trim();
  if (selectedHostName !== hostName) {
    await page.locator(".host-picker").click();
    const targetHost = page
      .locator(".host-menu-row")
      .filter({ hasText: hostName });
    await expect(targetHost).toHaveCount(1);
    await targetHost.click();
  }
  await expect(page.locator(".host-picker-copy strong")).toHaveText(hostName);
  await expect(page.locator(".host-picker-copy")).toContainText("Online");
}
function recordObject(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object"
    ? (value as Record<string, unknown>)
    : null;
}

test("a loaded Thread is usable and a prompt creates a streaming Thread", async ({
  page,
}) => {
  test.setTimeout(240_000);

  const password = requiredEnvironment("GPT_REMOTE_LIVE_OWNER_PASSWORD");
  const loadedThreadId = requiredEnvironment("GPT_REMOTE_LIVE_THREAD_ID");
  const hostName = requiredEnvironment("GPT_REMOTE_LIVE_HOST_NAME");
  const projectId = requiredEnvironment("GPT_REMOTE_LIVE_PROJECT_ID");
  const modelId = requiredEnvironment("GPT_REMOTE_LIVE_MODEL_ID");
  const marker = requiredEnvironment("GPT_REMOTE_LIVE_PROMPT_MARKER");
  const resultPath = process.env.GPT_REMOTE_LIVE_RESULT_PATH;

  const frames: ObservedFrame[] = [];
  let frameOrder = 0;
  page.on("websocket", (socket) => {
    socket.on("framereceived", (event) => {
      let message: Record<string, unknown>;
      try {
        message = JSON.parse(event.payload.toString()) as Record<
          string,
          unknown
        >;
      } catch {
        return;
      }

      const type = String(message.type ?? "");
      const params = recordObject(message.params);
      const thread = recordObject(params?.thread);
      const conversation = recordObject(params?.conversation);
      const turn = recordObject(params?.turn);
      const result = recordObject(message.result);
      const resultThread = recordObject(result?.thread);

      frames.push({
        order: ++frameOrder,
        observedAt: Date.now(),
        method: type === "notification" ? String(message.method ?? "") : null,
        threadId:
          (typeof params?.threadId === "string" && params.threadId) ||
          (typeof params?.conversationId === "string" &&
            params.conversationId) ||
          (typeof thread?.id === "string" && thread.id) ||
          (typeof conversation?.id === "string" && conversation.id) ||
          null,
        turnId:
          (typeof params?.turnId === "string" && params.turnId) ||
          (typeof turn?.id === "string" && turn.id) ||
          null,
        delta: typeof params?.delta === "string" ? params.delta : null,
        rpcThreadId:
          type === "rpc.response" &&
          typeof resultThread?.id === "string" &&
          resultThread.id
            ? resultThread.id
            : null,
      });
    });
  });

  await page.goto("/login");
  await expect(
    page.getByRole("heading", { name: "Welcome back" })
  ).toBeVisible();
  const signIn = page.getByRole("button", { name: "Sign in" });
  await expect(signIn).toBeEnabled();
  await page.locator('input[type="password"]').fill(password);
  await signIn.click();
  await page.waitForURL((url) => url.pathname === "/", { timeout: 60_000 });
  await expect(page.locator(".connection-line")).toContainText(
    "Gateway connected"
  );

  await selectOnlineHost(page, hostName);

  // First prove the explicitly loaded Thread is readable and driveable before
  // the prompt-created Thread flow begins.
  await page.goto(`/thread/${encodeURIComponent(loadedThreadId)}`);
  await selectOnlineHost(page, hostName);
  await expect(page.locator(".inline-loading")).toHaveCount(0);
  await expect(
    page.locator(".thread-empty, .user-message, .assistant-message").first()
  ).toBeVisible();
  await expect(page.locator(".form-error")).toHaveCount(0);
  const loadedComposer = page.getByRole("textbox", { name: "Message Codex" });
  await expect(loadedComposer).toBeEditable();
  await loadedComposer.fill("live smoke loaded-thread readiness check");
  await expect(
    page.getByRole("button", { name: "Send message" })
  ).toBeEnabled();
  await loadedComposer.fill("");

  // The actual live acceptance path starts from a fresh Thread Draft and must
  // create a new Thread through the Web Control Plane without losing the
  // selected Host to a full-page navigation.
  await page
    .locator(".view-topbar")
    .getByRole("button", { name: "New thread" })
    .click();
  await page.waitForURL((url) => url.pathname === "/");
  await expect(page.locator(".host-picker-copy strong")).toHaveText(hostName);
  const projectSelect = page.getByRole("combobox").first();
  await expect(projectSelect).toBeEnabled();
  await projectSelect.selectOption(projectId);
  const modelSelect = page.getByRole("combobox").nth(1);
  await expect(modelSelect).toBeEnabled();
  await modelSelect.selectOption(modelId);

  const prompt = `Reply with a sentence of at least 20 words that contains this exact token: ${marker}. Do not use tools.`;
  const newThreadComposer = page.getByRole("textbox", {
    name: "Message Codex",
  });
  await newThreadComposer.fill(prompt);
  const completionToast = page
    .locator(".notification-toast.complete")
    .filter({ hasText: "Codex finished a turn." });
  await expect(completionToast).toHaveCount(0);

  await page.evaluate(() => {
    const records: ToastObservation[] = [];
    (window as LiveToastWindow).__gptRemoteLiveCompletionToasts = records;
    const seen = new WeakSet<Element>();
    const scan = () => {
      for (const element of document.querySelectorAll(
        ".notification-toast.complete"
      )) {
        if (seen.has(element)) continue;
        seen.add(element);
        const text = element.textContent?.trim() ?? "";
        if (text.includes("Codex finished a turn.")) {
          records.push({ at: Date.now(), text });
        }
      }
    };
    new MutationObserver(scan).observe(document.body, {
      childList: true,
      subtree: true,
      characterData: true,
    });
    scan();
  });

  const observationStart = frameOrder;
  const newThreadNavigation = page.waitForURL(
    (url) => url.pathname.startsWith("/thread/"),
    { timeout: 120_000 }
  );
  const submittedAt = Date.now();
  await page.getByRole("button", { name: "Send message" }).click();

  await newThreadNavigation;
  const newThreadId = decodeURIComponent(
    new URL(page.url()).pathname.split("/").filter(Boolean).at(-1) ?? ""
  );
  expect(newThreadId).not.toBe("");
  if (resultPath) {
    writeFileSync(resultPath, JSON.stringify({ threadId: newThreadId }), {
      encoding: "utf8",
      mode: 0o600,
    });
  }
  expect(newThreadId).not.toBe(loadedThreadId);
  await expect(page.locator(".user-message").last()).toContainText(marker);

  await expect
    .poll(
      () =>
        frames.some(
          (frame) =>
            frame.order > observationStart &&
            ((frame.method === "thread/started" &&
              frame.threadId === newThreadId) ||
              frame.rpcThreadId === newThreadId)
        ),
      { timeout: 120_000 }
    )
    .toBe(true);
  await expect
    .poll(
      () =>
        frames.some(
          (frame) =>
            frame.order > observationStart &&
            frame.method === "turn/started" &&
            frame.threadId === newThreadId
        ),
      { timeout: 120_000 }
    )
    .toBe(true);

  const turnStarted = frames.find(
    (frame) =>
      frame.order > observationStart &&
      frame.method === "turn/started" &&
      frame.threadId === newThreadId
  );
  const newTurnId = turnStarted?.turnId ?? null;
  const belongsToNewTurn = (frame: ObservedFrame): boolean =>
    frame.threadId === newThreadId ||
    (newTurnId !== null && frame.turnId === newTurnId);

  await expect
    .poll(
      () =>
        frames.find(
          (frame) =>
            frame.order > observationStart &&
            frame.method === "item/agentMessage/delta" &&
            belongsToNewTurn(frame) &&
            Boolean(frame.delta)
        )?.order ?? 0,
      { timeout: 120_000 }
    )
    .toBeGreaterThan(0);
  await expect
    .poll(
      () =>
        frames.find(
          (frame) =>
            frame.order > observationStart &&
            frame.method === "turn/completed" &&
            belongsToNewTurn(frame)
        )?.order ?? 0,
      { timeout: 180_000 }
    )
    .toBeGreaterThan(0);

  const streamDelta = frames.find(
    (frame) =>
      frame.order > observationStart &&
      frame.method === "item/agentMessage/delta" &&
      belongsToNewTurn(frame) &&
      Boolean(frame.delta)
  );
  const completion = frames.find(
    (frame) =>
      frame.order > observationStart &&
      frame.method === "turn/completed" &&
      belongsToNewTurn(frame)
  );
  expect(streamDelta).toBeDefined();
  expect(completion).toBeDefined();
  expect(completion?.observedAt).toBeGreaterThanOrEqual(submittedAt);
  expect(streamDelta?.order).toBeLessThan(completion?.order ?? 0);
  expect(
    frames.find(
      (frame) =>
        frame.order > observationStart &&
        frame.order < (completion?.order ?? 0) &&
        frame.method === "turn/completed"
    )
  ).toBeUndefined();

  const completionObservedAt = completion?.observedAt ?? 0;
  await expect
    .poll(
      () =>
        page.evaluate(
          ({ completedAt, toleranceMs }) => {
            const records =
              (window as LiveToastWindow).__gptRemoteLiveCompletionToasts ?? [];
            return records.filter(
              (toast) => toast.at >= completedAt - toleranceMs
            ).length;
          },
          {
            completedAt: completionObservedAt,
            toleranceMs: TOAST_RENDER_TOLERANCE_MS,
          }
        ),
      { timeout: 30_000 }
    )
    .toBeGreaterThan(0);

  const toastTiming = await page.evaluate(
    ({ submittedAt, completedAt, toleranceMs }) => {
      const records =
        (window as LiveToastWindow).__gptRemoteLiveCompletionToasts ?? [];
      const targetTimes = records
        .filter((toast) => toast.at >= completedAt - toleranceMs)
        .map((toast) => toast.at);
      return {
        premature: records.filter(
          (toast) =>
            toast.at >= submittedAt && toast.at < completedAt - toleranceMs
        ).length,
        targetTimes,
      };
    },
    {
      submittedAt,
      completedAt: completionObservedAt,
      toleranceMs: TOAST_RENDER_TOLERANCE_MS,
    }
  );
  expect(toastTiming.premature).toBe(0);
  expect(toastTiming.targetTimes).not.toHaveLength(0);
  const targetToastAt = Math.min(...toastTiming.targetTimes);
  expect(
    frames.find(
      (frame) =>
        frame.order > observationStart &&
        frame.method === "turn/completed" &&
        !belongsToNewTurn(frame) &&
        frame.observedAt <= targetToastAt
    )
  ).toBeUndefined();
  await expect(completionToast.last()).toBeVisible({ timeout: 30_000 });
  await expect(page.locator(".assistant-message").last()).toContainText(
    marker,
    {
      timeout: 180_000,
    }
  );
  await expect(page.locator(".typing-row")).toHaveCount(0);
});
