import { cn } from "@/lib/utils";

const colors: Record<string, string> = {
  online: "bg-success",
  connected: "bg-success",
  pending: "bg-warning",
  incompatible: "bg-destructive",
};

export function StatusDot({
  status,
  className,
}: {
  status: string;
  className?: string;
}) {
  return (
    <span
      aria-hidden="true"
      className={cn(
        "status-dot inline-block size-2 shrink-0 rounded-full",
        colors[status] ?? "bg-muted-foreground/40",
        className
      )}
    />
  );
}
