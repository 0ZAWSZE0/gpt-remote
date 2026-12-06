import { useMemo, useState } from "react";
import { Check, ChevronDown, ShieldAlert, X } from "lucide-react";
import type { ServerRequest } from "./types";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Card,
  CardFooter,
  CardHeader,
  CardPanel,
  CardTitle,
  CardDescription,
} from "@/components/ui/card";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Radio, RadioGroup } from "@/components/ui/radio-group";
import { cn } from "@/lib/utils";

interface RequestQuestion {
  id: string;
  header: string;
  question: string;
  isOther?: boolean;
  isSecret?: boolean;
  options?: Array<{ label: string; description: string }> | null;
}

function record(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object"
    ? (value as Record<string, unknown>)
    : null;
}

function approvalTitle(method: string): string {
  if (method.includes("command") || method === "execCommandApproval")
    return "命令执行批准";
  if (
    method.includes("fileChange") ||
    method.includes("Patch") ||
    method.includes("patch")
  )
    return "文件修改批准";
  if (method.includes("permission")) return "权限批准";
  if (method.includes("requestUserInput")) return "Codex 需要你的输入";
  if (method.includes("elicitation")) return "工具需要输入";
  return "需要批准";
}

function approvalPreview(request: ServerRequest): string {
  const params = request.params;
  if (typeof params.command === "string") return params.command;
  if (Array.isArray(params.command)) return params.command.join(" ");
  if (typeof params.reason === "string" && params.reason) return params.reason;
  if (params.fileChanges && typeof params.fileChanges === "object") {
    return Object.keys(params.fileChanges as Record<string, unknown>).join(
      "\n"
    );
  }
  return JSON.stringify(params, null, 2);
}

function buildApprovalResult(
  method: string,
  approve: boolean,
  params: Record<string, unknown>
): { result?: unknown; error?: { code: number; message: string } } {
  if (!approve) {
    if (method.includes("permission")) {
      return {
        error: { code: -32000, message: "Permission denied by the Owner" },
      };
    }
    if (method === "execCommandApproval" || method === "applyPatchApproval") {
      return {
        result: {
          decision: { denied: { rejection: "Declined from GPT Remote" } },
        },
      };
    }
    if (method.includes("requestUserInput")) return { result: { answers: {} } };
    if (method.includes("elicitation"))
      return { result: { action: "decline", content: null, _meta: null } };
    return { result: { decision: "decline" } };
  }

  if (method === "execCommandApproval" || method === "applyPatchApproval") {
    return { result: { decision: "approved" } };
  }
  if (method.includes("permission")) {
    const requested = record(params.permissions) ?? {};
    const granted: Record<string, unknown> = {};
    if (requested.network) granted.network = requested.network;
    if (requested.fileSystem) granted.fileSystem = requested.fileSystem;
    return { result: { permissions: granted, scope: "turn" } };
  }
  if (method.includes("requestUserInput")) {
    return { result: { answers: {} } };
  }
  if (method.includes("elicitation")) {
    return { result: { action: "accept", content: null, _meta: null } };
  }
  return { result: { decision: "accept" } };
}

export function ApprovalCard({
  request,
  onRespond,
}: {
  request: ServerRequest;
  onRespond(result?: unknown, error?: { code: number; message: string }): void;
}) {
  const [expanded, setExpanded] = useState(false);
  const [submitting, setSubmitting] = useState(false);
  const questions = useMemo<RequestQuestion[]>(() => {
    if (!Array.isArray(request.params.questions)) return [];
    return request.params.questions.filter(
      (question): question is RequestQuestion => Boolean(record(question)?.id)
    );
  }, [request.params.questions]);
  const [answers, setAnswers] = useState<Record<string, string>>({});

  function respond(approve: boolean) {
    setSubmitting(true);
    const response = buildApprovalResult(
      request.method,
      approve,
      request.params
    );
    onRespond(response.result, response.error);
  }

  function submitQuestions() {
    setSubmitting(true);
    const mapped = Object.fromEntries(
      questions.map((question) => [
        question.id,
        { answers: answers[question.id] ? [answers[question.id]] : [] },
      ])
    );
    onRespond({ answers: mapped });
  }

  const questionsMode = questions.length > 0;

  return (
    <Card className="approval-card border-warning/40" aria-live="polite">
      <CardHeader>
        <div className="flex items-start gap-3">
          <div className="approval-icon grid size-8 shrink-0 place-items-center rounded-lg bg-warning/10 text-warning-foreground">
            <ShieldAlert className="size-4" />
          </div>
          <div className="min-w-0">
            <span className="text-xs font-medium text-muted-foreground">
              此操作需要你的批准
            </span>
            <CardTitle render={<h3 />} className="text-base">
              {approvalTitle(request.method)}
            </CardTitle>
            <CardDescription className="font-mono text-xs break-all">
              {request.method}
            </CardDescription>
          </div>
        </div>
      </CardHeader>

      <CardPanel className="flex flex-col gap-3">
        {typeof request.params.reason === "string" && request.params.reason ? (
          <Alert variant="warning" className="approval-reason">
            <AlertDescription>{request.params.reason}</AlertDescription>
          </Alert>
        ) : null}

        {questionsMode ? (
          <div className="question-list flex flex-col gap-4">
            {questions.map((question) => {
              const labelId = `question-${request.id}-${question.id}`;
              return (
                <div
                  className="question-item flex flex-col gap-2"
                  key={question.id}
                >
                  <Label
                    id={labelId}
                    className="flex flex-col items-start gap-0.5"
                  >
                    <strong className="text-sm font-medium">
                      {question.header || question.question}
                    </strong>
                    {question.header &&
                    question.header !== question.question ? (
                      <span className="text-xs font-normal text-muted-foreground">
                        {question.question}
                      </span>
                    ) : null}
                  </Label>
                  {question.options?.length ? (
                    <RadioGroup
                      aria-labelledby={labelId}
                      value={answers[question.id] ?? ""}
                      onValueChange={(value) =>
                        setAnswers((current) => ({
                          ...current,
                          [question.id]: String(value),
                        }))
                      }
                      className="gap-2"
                    >
                      {question.options.map((option) => (
                        <Label
                          key={option.label}
                          className="flex cursor-pointer items-start gap-2.5 rounded-lg border p-2.5 font-normal has-data-checked:border-primary/40 has-data-checked:bg-accent"
                        >
                          <Radio
                            value={option.label}
                            aria-label={option.label}
                            className="mt-0.5"
                          />
                          <span className="flex flex-col">
                            <span className="text-sm font-medium">
                              {option.label}
                            </span>
                            {option.description ? (
                              <span className="text-xs text-muted-foreground">
                                {option.description}
                              </span>
                            ) : null}
                          </span>
                        </Label>
                      ))}
                    </RadioGroup>
                  ) : (
                    <Input
                      aria-labelledby={labelId}
                      type={question.isSecret ? "password" : "text"}
                      value={answers[question.id] ?? ""}
                      onChange={(event) =>
                        setAnswers((current) => ({
                          ...current,
                          [question.id]: event.target.value,
                        }))
                      }
                    />
                  )}
                </div>
              );
            })}
          </div>
        ) : (
          <div
            className={cn(
              "approval-command flex flex-col gap-2",
              expanded && "expanded"
            )}
          >
            <pre className="max-h-48 overflow-auto rounded-lg border bg-muted/60 p-3 font-mono text-xs whitespace-pre-wrap break-all">
              {approvalPreview(request)}
            </pre>
            <Button
              variant="ghost"
              size="xs"
              className="approval-expand self-start"
              onClick={() => setExpanded((value) => !value)}
            >
              <ChevronDown
                className={cn("transition-transform", expanded && "rotate-180")}
              />{" "}
              {expanded ? "收起详情" : "查看完整详情"}
            </Button>
            {expanded ? (
              <pre className="approval-json max-h-72 overflow-auto rounded-lg border bg-muted/60 p-3 font-mono text-xs">
                {JSON.stringify(request.params, null, 2)}
              </pre>
            ) : null}
          </div>
        )}
      </CardPanel>

      <CardFooter className="approval-actions flex-wrap gap-2">
        {questionsMode ? (
          <Button
            loading={submitting}
            disabled={questions.some((question) => !answers[question.id])}
            onClick={submitQuestions}
          >
            <Check /> 发送回答
          </Button>
        ) : (
          <Button loading={submitting} onClick={() => respond(true)}>
            <Check /> 批准一次
          </Button>
        )}
        <Button
          variant="outline"
          disabled={submitting}
          onClick={() => respond(false)}
        >
          <X /> 拒绝
        </Button>
        <span className="approval-footnote ml-auto text-xs text-muted-foreground">
          仅本次有效 · 不会授予永久权限
        </span>
      </CardFooter>
    </Card>
  );
}
