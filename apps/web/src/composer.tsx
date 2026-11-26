import { useRef, type KeyboardEvent, type ReactNode } from "react";
import { ArrowUp, LoaderCircle, Paperclip, Square } from "lucide-react";

export interface ComposerProps {
  value: string;
  onChange(value: string): void;
  onSubmit(): void;
  onStop?: (() => void) | undefined;
  disabled?: boolean | undefined;
  running?: boolean | undefined;
  sending?: boolean | undefined;
  placeholder?: string | undefined;
  footer?: ReactNode | undefined;
  attachmentsDisabled?: boolean | undefined;
}

export function Composer({
  value,
  onChange,
  onSubmit,
  onStop,
  disabled = false,
  running = false,
  sending = false,
  placeholder = "Message Codex…",
  footer,
  attachmentsDisabled = true,
}: ComposerProps) {
  const textareaRef = useRef<HTMLTextAreaElement>(null);

  function resize() {
    const textarea = textareaRef.current;
    if (!textarea) return;
    textarea.style.height = "0px";
    textarea.style.height = `${Math.min(textarea.scrollHeight, 220)}px`;
  }

  function handleKeyDown(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.key === "Enter" && !event.shiftKey && !event.nativeEvent.isComposing) {
      event.preventDefault();
      if (!disabled && value.trim()) onSubmit();
    }
  }

  return (
    <div className={`composer ${disabled ? "disabled" : ""}`}>
      <textarea
        ref={textareaRef}
        value={value}
        rows={1}
        onChange={(event) => {
          onChange(event.target.value);
          resize();
        }}
        onKeyDown={handleKeyDown}
        placeholder={placeholder}
        disabled={disabled}
        aria-label="Message Codex"
      />
      <div className="composer-toolbar">
        <div className="composer-left">
          <button
            className="icon-button"
            type="button"
            disabled={attachmentsDisabled || disabled}
            title={attachmentsDisabled ? "Attachments are not enabled yet" : "Attach files"}
            aria-label="Attach files"
          >
            <Paperclip size={18} />
          </button>
          {footer}
        </div>
        <div className="composer-actions">
          {running && onStop ? (
            <button className="composer-stop" type="button" onClick={onStop} title="Stop turn" aria-label="Stop turn">
              <Square size={14} fill="currentColor" />
            </button>
          ) : null}
          <button
            className="composer-send"
            type="button"
            onClick={onSubmit}
            disabled={disabled || sending || !value.trim()}
            aria-label={running ? "Steer turn" : "Send message"}
          >
            {sending ? <LoaderCircle className="spin" size={18} /> : <ArrowUp size={19} />}
          </button>
        </div>
      </div>
    </div>
  );
}

