import { useState } from "react";
import { Check, Hand, Settings, ShieldAlert, ShieldCheck } from "lucide-react";
import { Popover, PopoverPopup, PopoverTrigger } from "@/components/ui/popover";
import { cn } from "@/lib/utils";

export type ApprovalPresetId = "request" | "auto" | "full-access" | "custom";

export interface ApprovalPreset {
  id: ApprovalPresetId;
  label: string;
  triggerLabel: string;
  description: string;
  danger?: boolean;
  threadParams: Record<string, unknown>;
  turnParams: Record<string, unknown>;
}

export const APPROVAL_PRESETS: ApprovalPreset[] = [
  {
    id: "request",
    label: "请求批准",
    triggerLabel: "请求批准",
    description: "编辑外部文件和使用互联网时始终询问",
    threadParams: {
      approvalPolicy: "on-request",
      approvalsReviewer: "user",
      sandbox: "workspace-write",
    },
    turnParams: {
      approvalPolicy: "on-request",
      approvalsReviewer: "user",
      sandboxPolicy: {
        type: "workspaceWrite",
        writableRoots: [],
        networkAccess: false,
        excludeTmpdirEnvVar: false,
        excludeSlashTmp: false,
      },
    },
  },
  {
    id: "auto",
    label: "帮我批准",
    triggerLabel: "帮我批准",
    description: "仅对检测到的风险操作请求批准",
    threadParams: {
      approvalPolicy: "on-request",
      approvalsReviewer: "guardian_subagent",
      sandbox: "workspace-write",
    },
    turnParams: {
      approvalPolicy: "on-request",
      approvalsReviewer: "guardian_subagent",
      sandboxPolicy: {
        type: "workspaceWrite",
        writableRoots: [],
        networkAccess: false,
        excludeTmpdirEnvVar: false,
        excludeSlashTmp: false,
      },
    },
  },
  {
    id: "full-access",
    label: "完全访问权限",
    triggerLabel: "完全访问",
    description: "可不受限制地访问互联网和你电脑上的任何文件",
    danger: true,
    threadParams: {
      approvalPolicy: "never",
      approvalsReviewer: "user",
      sandbox: "danger-full-access",
    },
    turnParams: {
      approvalPolicy: "never",
      approvalsReviewer: "user",
      sandboxPolicy: { type: "dangerFullAccess" },
    },
  },
  {
    id: "custom",
    label: "自定义 (config.toml)",
    triggerLabel: "自定义",
    description: "使用 config.toml 中定义的权限",
    threadParams: {},
    turnParams: {},
  },
];

export function getApprovalPreset(id: ApprovalPresetId): ApprovalPreset {
  return (
    APPROVAL_PRESETS.find((preset) => preset.id === id) ?? APPROVAL_PRESETS[3]!
  );
}

export function detectApprovalPreset({
  approvalPolicy,
  approvalsReviewer,
  sandbox,
}: {
  approvalPolicy?: unknown;
  approvalsReviewer?: string | undefined;
  sandbox?: { type?: string } | undefined;
}): ApprovalPresetId {
  if (approvalPolicy === "never" && sandbox?.type === "dangerFullAccess") {
    return "full-access";
  }
  if (
    approvalPolicy === "on-request" &&
    approvalsReviewer === "guardian_subagent"
  ) {
    return "auto";
  }
  if (
    approvalPolicy === "on-request" &&
    (!sandbox?.type || sandbox.type === "workspaceWrite")
  ) {
    return "request";
  }
  return "custom";
}

function PresetIcon({
  id,
  className,
}: {
  id: ApprovalPresetId;
  className?: string;
}) {
  if (id === "request") return <Hand className={className} />;
  if (id === "auto") return <ShieldCheck className={className} />;
  if (id === "full-access") return <ShieldAlert className={className} />;
  return <Settings className={className} />;
}

export function ApprovalPolicyMenu({
  value,
  onChange,
  disabled,
}: {
  value: ApprovalPresetId;
  onChange(value: ApprovalPresetId): void;
  disabled?: boolean | undefined;
}) {
  const [open, setOpen] = useState(false);
  const current = getApprovalPreset(value);

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger
        disabled={disabled}
        render={
          <button
            type="button"
            className={cn(
              "approval-policy-trigger inline-flex cursor-pointer items-center gap-1.5 rounded-full px-2 py-1 text-xs font-medium transition-colors hover:bg-accent disabled:pointer-events-none disabled:opacity-50",
              current.danger
                ? "text-warning-foreground"
                : "text-muted-foreground hover:text-foreground"
            )}
            aria-label="审批策略"
          />
        }
      >
        <span>{current.triggerLabel}</span>
      </PopoverTrigger>
      <PopoverPopup side="top" align="start" className="w-80 p-2">
        <div className="flex flex-col gap-1">
          <div className="flex items-center justify-between px-2 py-1.5 text-xs text-muted-foreground">
            <span>应如何批准 Codex 操作?</span>
          </div>
          {APPROVAL_PRESETS.map((preset) => {
            const selected = preset.id === current.id;
            return (
              <button
                key={preset.id}
                type="button"
                className={cn(
                  "flex w-full cursor-pointer items-start gap-2.5 rounded-lg px-2 py-2 text-left transition-colors hover:bg-accent",
                  selected && "bg-accent/60"
                )}
                onClick={() => {
                  onChange(preset.id);
                  setOpen(false);
                }}
              >
                <PresetIcon
                  id={preset.id}
                  className={cn(
                    "mt-0.5 size-4 shrink-0",
                    preset.danger
                      ? "text-warning-foreground"
                      : "text-muted-foreground"
                  )}
                />
                <span className="flex min-w-0 flex-1 flex-col gap-0.5">
                  <span
                    className={cn(
                      "text-sm font-medium leading-snug",
                      preset.danger
                        ? "text-warning-foreground"
                        : "text-foreground"
                    )}
                  >
                    {preset.label}
                  </span>
                  <span
                    className={cn(
                      "text-xs leading-snug",
                      preset.danger
                        ? "text-warning-foreground/80"
                        : "text-muted-foreground"
                    )}
                  >
                    {preset.description}
                  </span>
                </span>
                {selected ? (
                  <Check
                    className={cn(
                      "mt-1 size-4 shrink-0",
                      preset.danger
                        ? "text-warning-foreground"
                        : "text-foreground"
                    )}
                  />
                ) : null}
              </button>
            );
          })}
        </div>
      </PopoverPopup>
    </Popover>
  );
}
