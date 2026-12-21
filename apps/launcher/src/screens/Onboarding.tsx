import type { SystemScan } from "@patina/bindings/SystemScan";
import { Badge, Button, ErrorState, Logo, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowLeft, CircleCheck, FolderOpen, HardDrive, RotateCw, Server } from "lucide-react";
import { useEffect, useState } from "react";
import { StoreIcon } from "../components/BrandIcon";
import { describeError, QueryError } from "../components/ErrorMessage";
import { ReorganizeDialog } from "../components/ReorganizeRoms";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes } from "../lib/format";
import { api } from "../lib/ipc";
import { storeLabel } from "../lib/labels";
import { invalidateDiscover, keys, useDepotStatus } from "../lib/queries";
import { FavouriteGrid } from "./discover/FavouritePicker";
import { LinkForm } from "./settings/Depot";

type Step = "welcome" | "stores" | "depot" | "folder" | "taste";

const CATALOG_CHANGED_EVENT = "catalog-changed";

export function Onboarding() {
  const { t } = useI18n();
  const client = useQueryClient();
  const [step, setStep] = useState<Step>("welcome");
  const [libraryPath, setLibraryPath] = useState<string | null>(null);
  const scan = useQuery({ queryKey: keys.system, queryFn: api.scanSystem });
  const [isOrganizing, setIsOrganizing] = useState(false);
  const enterLibrary = async () => {
    await client.invalidateQueries({ queryKey: keys.bootstrap });
    await client.invalidateQueries({ queryKey: keys.games });
  };
  const finish = useMutation({
    mutationFn: (path: string | null) => api.completeOnboarding(path),
    onSuccess: async () => {
      // ROMs found outside the library layout: offer to organize them first.
      const plan = await api.planReorganization().catch(() => null);
      if (plan && plan.items.length > 0) {
        client.setQueryData(keys.reorganizePlan, plan);
        setIsOrganizing(true);
        return;
      }
      setStep("taste");
    },
  });
  const chosenPath = libraryPath ?? scan.data?.suggested_library_path ?? null;

  return (
    <div className="flex h-full items-center justify-center p-8">
      <div className="w-full max-w-xl rounded-lg border border-border bg-surface p-8">
        <Logo size={32} className="mb-8" />
        {step === "welcome" && (
          <>
            <h1 className="font-semibold text-2xl text-fg">{t("onboarding-welcome-title")}</h1>
            <p className="mt-3 text-fg-muted">{t("onboarding-welcome-body")}</p>
            <div className="mt-8 flex justify-end">
              <Button onClick={() => setStep("stores")} autoFocus>
                {t("action-get-started")}
              </Button>
            </div>
          </>
        )}
        {step === "stores" && (
          <>
            <h1 className="font-semibold text-2xl text-fg">{t("onboarding-stores-title")}</h1>
            <div className="mt-6">
              <StoreList
                scan={scan.data}
                isPending={scan.isPending}
                error={scan.error}
                onRetry={() => void scan.refetch()}
              />
            </div>
            <Footer
              onBack={() => setStep("welcome")}
              onNext={() => setStep("depot")}
              nextLabel={t("action-continue")}
            />
          </>
        )}
        {step === "depot" && (
          <>
            <h1 className="font-semibold text-2xl text-fg">{t("onboarding-depot-title")}</h1>
            <p className="mt-3 text-fg-muted">{t("onboarding-depot-body")}</p>
            <div className="mt-6">
              <DepotStep />
            </div>
            <Footer
              onBack={() => setStep("stores")}
              onNext={() => setStep("folder")}
              nextLabel={t("action-continue")}
            />
          </>
        )}
        {step === "taste" && (
          <>
            <h1 className="font-semibold text-2xl text-fg">{t("onboarding-taste-title")}</h1>
            <p className="mt-3 text-fg-muted">{t("onboarding-taste-body")}</p>
            <TasteStep />
            <div className="mt-8 flex justify-between">
              <Button variant="ghost" onClick={() => void enterLibrary()}>
                {t("action-skip")}
              </Button>
              <Button onClick={() => void enterLibrary()}>{t("action-finish-setup")}</Button>
            </div>
          </>
        )}
        {step === "folder" && (
          <>
            <h1 className="font-semibold text-2xl text-fg">{t("onboarding-folder-title")}</h1>
            <p className="mt-3 text-fg-muted">{t("onboarding-folder-body")}</p>
            <div className="mt-6 rounded-md border border-border bg-surface-raised p-4">
              {chosenPath ? (
                <p className="break-all font-mono text-fg text-sm">{chosenPath}</p>
              ) : (
                <p className="text-fg-muted">{t("onboarding-folder-none")}</p>
              )}
              <DriveSummary scan={scan.data} path={chosenPath} />
            </div>
            <div className="mt-3 flex flex-wrap gap-2">
              <Button
                variant="secondary"
                size="sm"
                icon={FolderOpen}
                onClick={async () => {
                  const picked = await open({
                    directory: true,
                    multiple: false,
                    title: t("onboarding-folder-title"),
                  });
                  if (typeof picked === "string") setLibraryPath(picked);
                }}
              >
                {t("action-choose-folder")}
              </Button>
              <Button
                variant="ghost"
                size="sm"
                isLoading={finish.isPending && finish.variables === null}
                onClick={() => finish.mutate(null)}
              >
                {t("action-skip-folder")}
              </Button>
            </div>
            {finish.isError && (
              <p role="alert" className="mt-4 text-danger">
                {describeError(t, finish.error)}
              </p>
            )}
            <Footer
              onBack={() => setStep("depot")}
              onNext={() => finish.mutate(chosenPath)}
              nextLabel={finish.isPending ? t("onboarding-importing") : t("action-finish-setup")}
              isNextLoading={finish.isPending && finish.variables !== null}
              isNextDisabled={!chosenPath}
            />
          </>
        )}
      </div>
      <ReorganizeDialog
        isOpen={isOrganizing}
        onClose={() => {
          setIsOrganizing(false);
          setStep("taste");
        }}
      />
    </div>
  );
}

/** Optional: linking now lets the first library include the Depot's games. */
function DepotStep() {
  const { t } = useI18n();
  const status = useDepotStatus();
  if (status.isPending) return <Skeleton className="h-24" />;
  if (status.isError) {
    return <QueryError error={status.error} onRetry={() => void status.refetch()} />;
  }
  if (status.data.is_linked) {
    return (
      <div className="flex items-center gap-3 rounded-md border border-border bg-surface-raised p-4">
        <Server aria-hidden size={20} className="text-accent" />
        <div className="min-w-0 flex-1">
          <p className="font-semibold text-fg">{status.data.depot_name}</p>
          <p className="truncate text-fg-muted">{status.data.url}</p>
        </div>
        <Badge tone="success" icon={CircleCheck}>
          {t("onboarding-depot-linked")}
        </Badge>
      </div>
    );
  }
  return <LinkForm />;
}

function StoreList({
  scan,
  isPending,
  error,
  onRetry,
}: {
  scan?: SystemScan;
  isPending: boolean;
  error: unknown;
  onRetry: () => void;
}) {
  const { t } = useI18n();
  if (isPending) {
    return (
      <div className="flex flex-col gap-2" aria-busy="true">
        <Skeleton className="h-14" />
        <Skeleton className="h-14" />
      </div>
    );
  }
  if (error || !scan) {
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
  if (scan.stores.length === 0)
    return <p className="text-fg-muted">{t("onboarding-stores-empty")}</p>;
  return (
    <ul className="flex flex-col gap-2">
      {scan.stores.map((store) => (
        <li
          key={`${store.store}-${store.location}`}
          className="flex items-center gap-3 rounded-md border border-border bg-surface-raised p-3"
        >
          <StoreIcon store={store.store} size={20} className="text-fg" />
          <div className="min-w-0 flex-1">
            <p className="text-fg">{storeLabel(t, store.store)}</p>
            <p className="truncate font-mono text-fg-subtle text-xs">{store.location}</p>
          </div>
          {store.game_count !== null && (
            <Badge tone="success" icon={CircleCheck}>
              {t("game-count", { count: store.game_count })}
            </Badge>
          )}
        </li>
      ))}
    </ul>
  );
}

function DriveSummary({ scan, path }: { scan?: SystemScan; path: string | null }) {
  const { locale, t } = useI18n();
  if (!scan || !path) return null;
  const drive = scan.drives
    .filter((candidate) => path.startsWith(candidate.mount_point))
    .sort((left, right) => right.mount_point.length - left.mount_point.length)[0];
  if (!drive) return null;
  return (
    <p className="mt-2 flex items-center gap-2 text-fg-muted text-xs tabular-nums">
      <HardDrive aria-hidden size={14} />
      {t("drive-free", {
        free: formatBytes(locale, drive.free_bytes),
        total: formatBytes(locale, drive.total_bytes),
      })}
    </p>
  );
}

type FooterProps = {
  onBack: () => void;
  onNext: () => void;
  nextLabel: string;
  isNextLoading?: boolean;
  isNextDisabled?: boolean;
};

function Footer({ onBack, onNext, nextLabel, isNextLoading, isNextDisabled }: FooterProps) {
  const { t } = useI18n();
  return (
    <div className="mt-8 flex justify-between">
      <Button variant="ghost" icon={ArrowLeft} onClick={onBack}>
        {t("action-back")}
      </Button>
      <Button onClick={onNext} isLoading={isNextLoading} disabled={isNextDisabled} autoFocus>
        {nextLabel}
      </Button>
    </div>
  );
}

/**
 * Favourites to seed recommendations. Store games arrive while the first
 * catalog refresh runs, so the grid refreshes when the catalog changes.
 */
function TasteStep() {
  const client = useQueryClient();
  useEffect(() => {
    void api.refreshCatalog();
    const unlisten = listen(CATALOG_CHANGED_EVENT, () => invalidateDiscover(client));
    return () => {
      void unlisten.then((stop) => stop());
    };
  }, [client]);
  return (
    <div className="mt-6 max-h-[50vh] overflow-y-auto p-1">
      <FavouriteGrid />
    </div>
  );
}
