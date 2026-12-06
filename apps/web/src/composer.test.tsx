// @vitest-environment jsdom
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Composer } from "./composer";

beforeAll(() => {
  if (typeof globalThis.ResizeObserver === "undefined") {
    globalThis.ResizeObserver = class {
      observe() {}
      unobserve() {}
      disconnect() {}
    };
  }
});

afterEach(() => cleanup());

describe("Composer", () => {
  it("submits on Enter but preserves Shift+Enter for a new line", () => {
    const onSubmit = vi.fn();
    render(
      <Composer
        value="Inspect the project"
        onChange={() => undefined}
        onSubmit={onSubmit}
      />
    );
    const textbox = screen.getByRole("textbox", { name: "给 Codex 发消息" });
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
      />
    );
    expect(
      (screen.getByRole("button", { name: "发送消息" }) as HTMLButtonElement)
        .disabled
    ).toBe(true);
    expect(
      (screen.getByRole("button", { name: "添加附件" }) as HTMLButtonElement)
        .disabled
    ).toBe(true);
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
      />
    );
    fireEvent.click(screen.getByRole("button", { name: "停止本轮" }));
    expect(onStop).toHaveBeenCalledTimes(1);
    expect(
      screen.getByPlaceholderText("Steer the active turn...")
    ).toBeTruthy();
  });

  it("handles pasting files/images and ignores plain text paste for attachments", () => {
    const onAddFiles = vi.fn();
    render(
      <Composer
        value=""
        onChange={() => undefined}
        onSubmit={() => undefined}
        attachmentsDisabled={false}
        onAddFiles={onAddFiles}
      />
    );
    const textbox = screen.getByRole("textbox", { name: "给 Codex 发消息" });

    fireEvent.paste(textbox, {
      clipboardData: {
        files: [],
        items: [{ kind: "string", type: "text/plain", getAsFile: () => null }],
      },
    });
    expect(onAddFiles).not.toHaveBeenCalled();

    const pastedImage = new File(["png"], "screenshot.png", {
      type: "image/png",
    });
    fireEvent.paste(textbox, {
      clipboardData: {
        files: [pastedImage],
        items: [
          { kind: "file", type: "image/png", getAsFile: () => pastedImage },
        ],
      },
    });
    expect(onAddFiles).toHaveBeenCalledTimes(1);
    expect(onAddFiles).toHaveBeenCalledWith([pastedImage]);
  });

  it("handles drag-and-drop file uploads with visual drop overlay", () => {
    const onAddFiles = vi.fn();
    const { container } = render(
      <Composer
        value=""
        onChange={() => undefined}
        onSubmit={() => undefined}
        attachmentsDisabled={false}
        onAddFiles={onAddFiles}
      />
    );
    const form = container.querySelector("form")!;
    const droppedFile = new File(["hello"], "notes.txt", {
      type: "text/plain",
    });

    fireEvent.dragEnter(form, {
      dataTransfer: { types: ["Files"], files: [droppedFile] },
    });
    expect(screen.getByTestId("composer-drop-overlay")).toBeTruthy();

    fireEvent.drop(form, {
      dataTransfer: { types: ["Files"], files: [droppedFile] },
    });
    expect(screen.queryByTestId("composer-drop-overlay")).toBeNull();
    expect(onAddFiles).toHaveBeenCalledTimes(1);
    expect(onAddFiles).toHaveBeenCalledWith([droppedFile]);
  });

  it("renders attachments, supports removal, and allows submitting with attachments only", () => {
    const onSubmit = vi.fn();
    const onRemoveAttachment = vi.fn();
    render(
      <Composer
        value=""
        onChange={() => undefined}
        onSubmit={onSubmit}
        attachmentsDisabled={false}
        onAddFiles={() => undefined}
        onRemoveAttachment={onRemoveAttachment}
        attachments={[
          {
            id: "att-1",
            name: "diagram.png",
            mimeType: "image/png",
            size: 2048,
            kind: "image",
            status: "ready",
            localPath: "/tmp/diagram.png",
            previewUrl: "/api/hosts/h1/image?path=%2Ftmp%2Fdiagram.png",
          },
        ]}
      />
    );

    expect(screen.getByText("diagram.png")).toBeTruthy();
    const sendButton = screen.getByRole("button", {
      name: "发送消息",
    }) as HTMLButtonElement;
    expect(sendButton.disabled).toBe(false);
    fireEvent.click(sendButton);
    expect(onSubmit).toHaveBeenCalledTimes(1);

    fireEvent.click(
      screen.getByRole("button", { name: "移除附件 diagram.png" })
    );
    expect(onRemoveAttachment).toHaveBeenCalledWith("att-1");
  });
});
