import { Button, cx, IconButton } from "@patina/ui";
import type { ComponentProps } from "react";
import { useBecameTrue } from "./gameMotion";

type Pressed = { isPressed: boolean };

/** A button that stays pressed. Its icon answers a press, not a vote that was there on arrival. */
export function PressButton({
  isPressed,
  className,
  ...rest
}: ComponentProps<typeof Button> & Pressed) {
  const hasLanded = useBecameTrue(isPressed);
  return (
    <Button
      aria-pressed={isPressed}
      className={cx(hasLanded && "press-pop", className)}
      {...rest}
    />
  );
}

/** `PressButton` for an icon alone. */
export function PressIconButton({
  isPressed,
  className,
  ...rest
}: ComponentProps<typeof IconButton> & Pressed) {
  const hasLanded = useBecameTrue(isPressed);
  return (
    <IconButton
      aria-pressed={isPressed}
      className={cx(hasLanded && "press-pop", className)}
      {...rest}
    />
  );
}
