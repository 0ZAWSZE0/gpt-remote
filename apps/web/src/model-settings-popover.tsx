import type { ModelOption } from "./types";
import { OptionSelect } from "./option-select";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import {
  Popover,
  PopoverPopup,
  PopoverTitle,
  PopoverTrigger,
} from "@/components/ui/popover";

export function ModelSettingsPopover({
  open,
  onOpenChange,
  models,
  modelId,
  modelLabel,
  effort,
  efforts,
  disabled,
  onModelChange,
  onEffortChange,
  onApply,
}: {
  open: boolean;
  onOpenChange(open: boolean): void;
  models: ModelOption[];
  modelId: string;
  modelLabel: string;
  effort: string;
  efforts: string[];
  disabled?: boolean | undefined;
  onModelChange(modelId: string): void;
  onEffortChange(effort: string): void;
  onApply?: (() => void) | undefined;
}) {
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      <PopoverTrigger
        disabled={disabled}
        render={
          <button
            type="button"
            className="model-pill inline-flex cursor-pointer items-center gap-1.5 rounded-full px-2 py-1 text-xs text-muted-foreground transition-colors hover:bg-accent hover:text-foreground disabled:pointer-events-none disabled:opacity-50"
            title="模型与推理强度"
          />
        }
      >
        <span
          className="inline-block size-3.5 shrink-0 rounded-full border-2 border-muted-foreground/70"
          aria-hidden="true"
        />
        <span className="max-w-36 truncate text-foreground/90">
          {modelLabel}
        </span>
        {effort ? (
          <span className="model-effort phone:hidden">{effort}</span>
        ) : null}
      </PopoverTrigger>
      <PopoverPopup side="top" align="end" className="settings-popover w-72">
        <div className="flex flex-col gap-3">
          <PopoverTitle className="text-sm font-semibold">
            运行设置
          </PopoverTitle>
          <Field>
            <FieldLabel>模型</FieldLabel>
            <OptionSelect
              aria-label="模型"
              value={modelId}
              options={models.map((model) => ({
                value: model.id,
                label: model.displayName,
              }))}
              onValueChange={onModelChange}
            />
          </Field>
          {efforts.length > 0 ? (
            <Field>
              <FieldLabel>推理强度</FieldLabel>
              <OptionSelect
                aria-label="推理强度"
                value={effort}
                options={efforts.map((value) => ({ value, label: value }))}
                onValueChange={onEffortChange}
              />
            </Field>
          ) : null}
          {onApply ? <Button onClick={onApply}>应用</Button> : null}
        </div>
      </PopoverPopup>
    </Popover>
  );
}
