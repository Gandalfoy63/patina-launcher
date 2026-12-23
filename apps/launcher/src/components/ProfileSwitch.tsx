import type { Profile } from "@patina/bindings/Profile";
import { Button, Dialog, Field, Input } from "@patina/ui";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { useT } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { readForProfile } from "../lib/queries";
import { shake } from "../shell/motion";
import { describeError } from "./ErrorMessage";

const MAX_PIN_LENGTH = 8;

/**
 * Switches profile. Leaving a child profile for one with a PIN asks for it
 * first; the backend checks the PIN and limits wrong attempts.
 */
export function useProfileSwitch(activeProfile: Profile | undefined) {
  const client = useQueryClient();
  const [pinTarget, setPinTarget] = useState<Profile | null>(null);
  const mutation = useMutation({
    mutationFn: ({ profileId, pin }: { profileId: string; pin?: string }) =>
      api.switchProfile(profileId, pin),
    onSuccess: () => {
      setPinTarget(null);
      readForProfile(client);
    },
  });
  const switchTo = (target: Profile) => {
    if (activeProfile?.is_child && target.has_pin) {
      mutation.reset();
      setPinTarget(target);
      return;
    }
    mutation.mutate({ profileId: target.id });
  };
  const dialog = (
    <PinDialog
      target={pinTarget}
      isPending={mutation.isPending}
      error={pinTarget ? mutation.error : null}
      onSubmit={(pin) => pinTarget && mutation.mutate({ profileId: pinTarget.id, pin })}
      onClose={() => setPinTarget(null)}
    />
  );
  return { switchTo, mutation, dialog };
}

type PinDialogProps = {
  target: Profile | null;
  isPending: boolean;
  error: Error | null;
  onSubmit: (pin: string) => void;
  onClose: () => void;
};

function PinDialog({ target, isPending, error, onSubmit, onClose }: PinDialogProps) {
  const t = useT();
  const [pin, setPin] = useState("");
  // A new target or a wrong PIN starts from an empty field, never old digits.
  // biome-ignore lint/correctness/useExhaustiveDependencies: reset when these change
  useEffect(() => setPin(""), [target, error]);
  const fieldRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (error) shake(fieldRef.current);
  }, [error]);
  return (
    <Dialog
      isOpen={target !== null}
      title={t("pin-title", { name: target?.name ?? "" })}
      closeLabel={t("action-cancel")}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t("action-cancel")}
          </Button>
          <Button isLoading={isPending} disabled={pin.length < 4} onClick={() => onSubmit(pin)}>
            {t("action-switch")}
          </Button>
        </>
      }
    >
      <div ref={fieldRef}>
        <Field label={t("pin-label")}>
          {(id) => (
            <Input
              id={id}
              type="password"
              inputMode="numeric"
              autoComplete="off"
              data-autofocus
              maxLength={MAX_PIN_LENGTH}
              value={pin}
              onChange={(event) => setPin(event.target.value.replace(/\D/g, ""))}
              onKeyDown={(event) => {
                if (event.key === "Enter" && pin.length >= 4) onSubmit(pin);
              }}
            />
          )}
        </Field>
      </div>
      {error && (
        <p role="alert" className="reveal-in mt-3 text-danger">
          {describeError(t, error)}
        </p>
      )}
    </Dialog>
  );
}
