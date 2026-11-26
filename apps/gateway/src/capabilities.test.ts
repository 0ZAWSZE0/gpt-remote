import { describe, expect, it } from "vitest";
import {
  ALLOWED_CLIENT_METHODS,
  ALLOWED_SERVER_METHODS,
  LEASE_CLIENT_METHODS,
  readNotificationThreadAndTurn,
  readThreadId,
  readTurnId,
} from "./capabilities.js";

describe("app-server capability policy", () => {
  it("allows thread work but blocks account, configuration, plugin, and arbitrary file methods", () => {
    expect(ALLOWED_CLIENT_METHODS.has("thread/read")).toBe(true);
    expect(ALLOWED_CLIENT_METHODS.has("turn/start")).toBe(true);
    expect(ALLOWED_CLIENT_METHODS.has("account/login")).toBe(false);
    expect(ALLOWED_CLIENT_METHODS.has("config/write")).toBe(false);
    expect(ALLOWED_CLIENT_METHODS.has("plugin/install")).toBe(false);
    expect(ALLOWED_CLIENT_METHODS.has("fs/readFile")).toBe(false);
  });

  it("requires a lease only for turn-driving methods", () => {
    expect(LEASE_CLIENT_METHODS).toEqual(new Set(["turn/start", "turn/steer", "turn/interrupt"]));
  });

  it("allows only approval and user-input server requests", () => {
    expect(ALLOWED_SERVER_METHODS.has("execCommandApproval")).toBe(true);
    expect(ALLOWED_SERVER_METHODS.has("item/fileChange/requestApproval")).toBe(true);
    expect(ALLOWED_SERVER_METHODS.has("account/login/request")).toBe(false);
  });

  it("reads ids from the supported app-server payload shapes", () => {
    expect(readThreadId({ threadId: "thread-1" })).toBe("thread-1");
    expect(readTurnId({ turn: { id: "turn-1" } })).toBe("turn-1");
    expect(readNotificationThreadAndTurn({ thread: { id: "thread-2" }, turn: { id: "turn-2" } })).toEqual({
      threadId: null,
      turnId: "turn-2",
    });
    expect(readNotificationThreadAndTurn({ threadId: "thread-3", turnId: "turn-3" })).toEqual({
      threadId: "thread-3",
      turnId: "turn-3",
    });
  });
});