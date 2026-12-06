import type { ReactNode } from "react";
import {
  Select,
  SelectItem,
  SelectPopup,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";

export interface SelectOption {
  value: string;
  label: string;
}

export function OptionSelect({
  value,
  onValueChange,
  options,
  disabled,
  icon,
  className,
  size,
  "aria-label": ariaLabel,
}: {
  value: string;
  onValueChange(value: string): void;
  options: SelectOption[];
  disabled?: boolean | undefined;
  icon?: ReactNode;
  className?: string | undefined;
  size?: "sm" | "default" | "lg" | undefined;
  "aria-label"?: string | undefined;
}) {
  return (
    <Select
      value={value}
      items={options}
      disabled={disabled}
      onValueChange={(next) => {
        if (typeof next === "string") onValueChange(next);
      }}
    >
      <SelectTrigger className={className} size={size} aria-label={ariaLabel}>
        {icon}
        <SelectValue />
      </SelectTrigger>
      <SelectPopup>
        {options.map((option) => (
          <SelectItem key={option.value} value={option.value}>
            {option.label}
          </SelectItem>
        ))}
      </SelectPopup>
    </Select>
  );
}
