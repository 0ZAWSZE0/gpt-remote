import { describe, expect, it } from "vitest";
import {
  detectApprovalPreset,
  getApprovalPreset,
} from "./approval-policy-menu";

describe("approval policy presets", () => {
  it("maps Codex thread/resume responses to the matching UI preset", () => {
    expect(
      detectApprovalPreset({
        approvalPolicy: "on-request",
        approvalsReviewer: "user",
        sandbox: { type: "workspaceWrite" },
      })
    ).toBe("request");

    expect(
      detectApprovalPreset({
        approvalPolicy: "on-request",
        approvalsReviewer: "guardian_subagent",
        sandbox: { type: "workspaceWrite" },
      })
    ).toBe("auto");

    expect(
      detectApprovalPreset({
        approvalPolicy: "never",
        approvalsReviewer: "user",
        sandbox: { type: "dangerFullAccess" },
      })
    ).toBe("full-access");

    expect(
      detectApprovalPreset({
        approvalPolicy: "untrusted",
        approvalsReviewer: "user",
        sandbox: { type: "readOnly" },
      })
    ).toBe("custom");
  });

  it("includes required SandboxPolicy fields on workspaceWrite turns", () => {
    const requestPreset = getApprovalPreset("request");
    expect(requestPreset.turnParams).toEqual({
      approvalPolicy: "on-request",
      approvalsReviewer: "user",
      sandboxPolicy: {
        type: "workspaceWrite",
        writableRoots: [],
        networkAccess: false,
        excludeTmpdirEnvVar: false,
        excludeSlashTmp: false,
      },
    });
  });
});
