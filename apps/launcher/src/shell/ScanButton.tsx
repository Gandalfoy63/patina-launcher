import { Button } from "@patina/ui";
import { RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { describeError } from "../components/ErrorMessage";
import { useT } from "../i18n/I18nProvider";
import { useImportLibrary } from "../lib/queries";

const STATUS_VISIBLE_MS = 6000;

/** Scans every source now and says what changed. */
export function ScanButton() {
  const t = useT();
  const scan = useImportLibrary();
  const [status, setStatus] = useState<string | null>(null);

  useEffect(() => {
    if (!status) return;
    const timer = window.setTimeout(() => setStatus(null), STATUS_VISIBLE_MS);
    return () => window.clearTimeout(timer);
  }, [status]);

  const run = () =>
    scan.mutate(undefined, {
      onSuccess: (report) => {
        const failed = report.sources.filter((source) => source.error !== null).length;
        setStatus(
          failed > 0
            ? t("scan-done-with-errors", { added: report.added, failed })
            : t("scan-done", { added: report.added, updated: report.updated }),
        );
      },
      onError: (error) => setStatus(describeError(t, error)),
    });

  return (
    <div className="flex items-center gap-3">
      <p aria-live="polite" className="hidden text-fg-muted text-sm md:block">
        {status}
      </p>
      <Button
        variant="secondary"
        size="sm"
        icon={RefreshCw}
        isLoading={scan.isPending}
        onClick={run}
      >
        {scan.isPending ? t("action-scanning") : t("action-scan")}
      </Button>
    </div>
  );
}
