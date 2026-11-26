// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ApprovalCard } from "./approval-card";
import type { ServerRequest } from "./types";

afterEach(() => cleanup());

function request(method: string, params: Record<string, unknown>): ServerRequest {
  return {
    id: "request-1",
    hostId: "host-1",
    method,
    params,
    receivedAt: 1,
  };
}

describe("ApprovalCard", () => {
  it("approves an app-server command request once with a non-persistent decision", () => {
    const respond = vi.fn();
    render(
      <ApprovalCard
        request={request("item/commandExecution/requestApproval", {
          threadId: "thread-1",
          reason: "Run the integration tests",
          command: "pnpm test",
        })}
        onRespond={respond}
      />,
    );
    expect(screen.getByText("pnpm test")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Approve once" }));
    expect(respond).toHaveBeenCalledWith({ decision: "accept" }, undefined);
  });

  it("maps a legacy exec approval denial to the official denial shape", () => {
    const respond = vi.fn();
    render(
      <ApprovalCard
        request={request("execCommandApproval", { command: "rm -rf build" })}
        onRespond={respond}
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Deny" }));
    expect(respond).toHaveBeenCalledWith(
      { decision: { denied: { rejection: "Declined from GPT Remote" } } },
      undefined,
    );
  });

  it("collects structured answers for requestUserInput", () => {
    const respond = vi.fn();
    render(
      <ApprovalCard
        request={request("item/tool/requestUserInput", {
          questions: [
            {
              id: "target",
              header: "Deployment target",
              question: "Which environment should be deployed?",
              options: [{ label: "staging", description: "Staging environment" }],
            },
          ],
        })}
        onRespond={respond}
      />,
    );
    const send = screen.getByRole("button", { name: "Send answer" }) as HTMLButtonElement;
    expect(send.disabled).toBe(true);
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "staging" } });
    expect(send.disabled).toBe(false);
    fireEvent.click(send);
    expect(respond).toHaveBeenCalledWith({ answers: { target: { answers: ["staging"] } } });
  });
});