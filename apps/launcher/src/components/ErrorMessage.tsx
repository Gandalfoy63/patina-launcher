import { Button, ErrorState } from "@patina/ui";
import { RotateCw } from "lucide-react";
import { type Translate, useT } from "../i18n/I18nProvider";
import { PatinaError } from "../lib/ipc";

/** What the user should read for a failed command: the code's message, never raw details. */
export function describeError(t: Translate, error: unknown): string {
  if (error instanceof PatinaError) return t(`error-${error.code}`);
  return t("error-internal");
}

export function QueryError({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  const t = useT();
  return (
    <ErrorState
      title={t("error-title")}
      message={describeError(t, error)}
      action={
        <Button variant="secondary" icon={RotateCw} onClick={onRetry}>
          {t("action-retry")}
        </Button>
      }
    />
  );
}
