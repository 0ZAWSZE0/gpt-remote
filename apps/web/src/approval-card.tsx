import { useMemo, useState } from "react";
import { Check, ChevronDown, LoaderCircle, ShieldAlert, X } from "lucide-react";
import type { ServerRequest } from "./types";

interface RequestQuestion {
  id: string;
  header: string;
  question: string;
  isOther?: boolean;
  isSecret?: boolean;
  options?: Array<{ label: string; description: string }> | null;
}

function record(value: unknown): Record<string, unknown> | null {
  return value && typeof value === "object" ? (value as Record<string, unknown>) : null;
}

function approvalTitle(method: string): string {
  if (method.includes("command") || method === "execCommandApproval") return "Command approval";
  if (method.includes("fileChange") || method.includes("Patch") || method.includes("patch")) return "File change approval";
  if (method.includes("permission")) return "Permission approval";
  if (method.includes("requestUserInput")) return "Codex needs input";
  if (method.includes("elicitation")) return "Tool requests input";
  return "Approval required";
}

function approvalPreview(request: ServerRequest): string {
  const params = request.params;
  if (typeof params.command === "string") return params.command;
  if (Array.isArray(params.command)) return params.command.join(" ");
  if (typeof params.reason === "string" && params.reason) return params.reason;
  if (params.fileChanges && typeof params.fileChanges === "object") {
    return Object.keys(params.fileChanges as Record<string, unknown>).join("\n");
  }
  return JSON.stringify(params, null, 2);
}

function buildApprovalResult(
  method: string,
  approve: boolean,
  params: Record<string, unknown>,
): { result?: unknown; error?: { code: number; message: string } } {
  if (!approve) {
    if (method.includes("permission")) {
      return { error: { code: -32000, message: "Permission denied by the Owner" } };
    }
    if (method === "execCommandApproval" || method === "applyPatchApproval") {
      return { result: { decision: { denied: { rejection: "Declined from GPT Remote" } } } };
    }
    if (method.includes("requestUserInput")) return { result: { answers: {} } };
    if (method.includes("elicitation")) return { result: { action: "decline", content: null, _meta: null } };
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
    return request.params.questions.filter((question): question is RequestQuestion => Boolean(record(question)?.id));
  }, [request.params.questions]);
  const [answers, setAnswers] = useState<Record<string, string>>({});

  function respond(approve: boolean) {
    setSubmitting(true);
    const response = buildApprovalResult(request.method, approve, request.params);
    onRespond(response.result, response.error);
  }

  function submitQuestions() {
    setSubmitting(true);
    const mapped = Object.fromEntries(
      questions.map((question) => [question.id, { answers: answers[question.id] ? [answers[question.id]] : [] }]),
    );
    onRespond({ answers: mapped });
  }

  const questionsMode = questions.length > 0;

  return (
    <section className="approval-card" aria-live="polite">
      <div className="approval-head">
        <div className="approval-icon"><ShieldAlert size={18} /></div>
        <div className="approval-copy">
          <span className="eyebrow">Action requires approval</span>
          <h3>{approvalTitle(request.method)}</h3>
          <p>{request.method}</p>
        </div>
      </div>

      {typeof request.params.reason === "string" && request.params.reason ? (
        <div className="approval-reason">{request.params.reason}</div>
      ) : null}

      {questionsMode ? (
        <div className="question-list">
          {questions.map((question) => (
            <label className="question-item" key={question.id}>
              <strong>{question.header || question.question}</strong>
              {question.header && question.header !== question.question ? <span>{question.question}</span> : null}
              {question.options?.length ? (
                <select
                  className="text-input"
                  value={answers[question.id] ?? ""}
                  onChange={(event) => setAnswers((current) => ({ ...current, [question.id]: event.target.value }))}
                >
                  <option value="">Choose an answer</option>
                  {question.options.map((option) => <option key={option.label} value={option.label}>{option.label}</option>)}
                </select>
              ) : (
                <input
                  className="text-input"
                  type={question.isSecret ? "password" : "text"}
                  value={answers[question.id] ?? ""}
                  onChange={(event) => setAnswers((current) => ({ ...current, [question.id]: event.target.value }))}
                />
              )}
            </label>
          ))}
        </div>
      ) : (
        <div className={`approval-command ${expanded ? "expanded" : ""}`}>
          <pre>{approvalPreview(request)}</pre>
          <button className="approval-expand" onClick={() => setExpanded((value) => !value)}>
            <ChevronDown size={14} className={expanded ? "rotated" : ""} /> {expanded ? "Hide details" : "Show full details"}
          </button>
          {expanded ? <pre className="approval-json">{JSON.stringify(request.params, null, 2)}</pre> : null}
        </div>
      )}

      <div className="approval-actions">
        {questionsMode ? (
          <button className="button primary" disabled={submitting || questions.some((question) => !answers[question.id])} onClick={submitQuestions}>
            {submitting ? <LoaderCircle className="spin" size={16} /> : <Check size={16} />} Send answer
          </button>
        ) : (
          <button className="button primary" disabled={submitting} onClick={() => respond(true)}>
            {submitting ? <LoaderCircle className="spin" size={16} /> : <Check size={16} />} Approve once
          </button>
        )}
        <button className="button secondary" disabled={submitting} onClick={() => respond(false)}>
          <X size={16} /> Deny
        </button>
      </div>
      <div className="approval-footnote">One-time decision · No permanent permission is granted</div>
    </section>
  );
}
