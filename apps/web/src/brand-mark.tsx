import { cn } from "@/lib/utils";

export function BrandMark({ className }: { className?: string }) {
  return (
    <div
      aria-hidden="true"
      className={cn(
        "grid size-9 shrink-0 place-items-center rounded-lg bg-primary font-mono text-sm font-semibold text-primary-foreground",
        className
      )}
    >
      ›_
    </div>
  );
}
