import type { ReactNode } from "react";
import { Menu } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export function ViewTopbar({
  onOpenNavigation,
  left,
  right,
  className,
}: {
  onOpenNavigation(): void;
  left?: ReactNode;
  right?: ReactNode;
  className?: string;
}) {
  return (
    <header
      className={cn(
        "view-topbar flex h-14 shrink-0 items-center justify-between gap-2 border-b bg-background px-3 phone:px-2.5",
        className
      )}
    >
      <div className="topbar-left flex min-w-0 items-center gap-1.5">
        <Button
          variant="ghost"
          size="icon-sm"
          className="mobile-only hidden mobile:inline-flex"
          onClick={onOpenNavigation}
          aria-label="打开导航"
        >
          <Menu />
        </Button>
        {left}
      </div>
      <div className="topbar-right flex shrink-0 items-center gap-1.5">
        {right}
      </div>
    </header>
  );
}
