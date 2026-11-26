// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Composer } from "./composer";

afterEach(() => cleanup());

describe("Composer", () => {
  it("submits on Enter but preserves Shift+Enter for a new line", () => {
    const onSubmit = vi.fn();
    render(
      <Composer
        value="Inspect the project"
        onChange={() => undefined}
        onSubmit={onSubmit}
      />,
    );
    const textbox = screen.getByRole("textbox", { name: "Message Codex" });
    fireEvent.keyDown(textbox, { key: "Enter", shiftKey: true });
    expect(onSubmit).not.toHaveBeenCalled();
    fireEvent.keyDown(textbox, { key: "Enter" });
    expect(onSubmit).toHaveBeenCalledTimes(1);
  });

  it("disables send and attachment controls while blocked", () => {
    render(
      <Composer
        value="Do not send"
        onChange={() => undefined}
        onSubmit={() => undefined}
        disabled
      />,
    );
    expect((screen.getByRole("button", { name: "Send message" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Attach files" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("shows Stop independently while a turn is running", () => {
    const onStop = vi.fn();
    render(
      <Composer
        value=""
        onChange={() => undefined}
        onSubmit={() => undefined}
        onStop={onStop}
        running
        placeholder="Steer the active turn..."
      />,
    );
    fireEvent.click(screen.getByRole("button", { name: "Stop turn" }));
    expect(onStop).toHaveBeenCalledTimes(1);
    expect(screen.getByPlaceholderText("Steer the active turn...")).toBeTruthy();
  });
});