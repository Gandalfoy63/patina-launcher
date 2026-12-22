import { Button } from "@patina/ui";
import { ArrowRight } from "lucide-react";
import type { ComponentProps } from "react";
import "./arrow-button.css";

type ArrowButtonProps = Omit<ComponentProps<typeof Button>, "variant" | "icon" | "size">;

/**
 * Onboarding's forward button: accent blue, large, with an arrow that
 * slides up from below on hover and keyboard focus.
 */
export function ArrowButton({ children, className, ...props }: ArrowButtonProps) {
  return (
    <Button variant="accent" size="lg" className={`arrow-button ${className ?? ""}`} {...props}>
      <span className="arrow-button-label">{children}</span>
      <span className="arrow-button-arrow" aria-hidden>
        <ArrowRight size={20} />
      </span>
    </Button>
  );
}
