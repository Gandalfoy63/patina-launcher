import type { ReorganizePlan } from "@patina/bindings/ReorganizePlan";
import type { TransferMode } from "@patina/bindings/TransferMode";
import { Badge, Button, Checkbox, Dialog, EmptyState, Field, Select, Skeleton } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { CircleAlert, FolderCheck, FolderTree, Undo2 } from "lucide-react";
import { useLayoutEffect, useRef, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { formatBytes, formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { platformLabel } from "../lib/labels";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

/**
 * Offers to move ROMs found in random folders into the library layout. The
 * plan is shown first; nothing moves until the user confirms, and the last
 * reorganization can be undone.
 */
export function ReorganizeRoms() {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const [isOpen, setIsOpen] = useState(false);
  const reviewRef = useRef<HTMLButtonElement>(null);
  const undo = useQuery({ queryKey: keys.reorganizeUndo, queryFn: api.getReorganizationUndo });
  const undoLast = useMutation({
    mutationFn: api.undoReorganization,
    // The undo button goes away, so focus moves to its neighbour instead of the page.
    onSuccess: () => reviewRef.current?.focus(),
    onSettled: () => {
      void client.invalidateQueries({ queryKey: keys.reorganizeUndo });
      void client.invalidateQueries({ queryKey: keys.reorganizePlan });
    },
  });

  return (
    <div className="flex flex-col gap-3">
      <h3 className="font-semibold text-fg">{t("reorganize-title")}</h3>
      <p className="text-fg-muted">{t("reorganize-description")}</p>
      <div className="flex flex-wrap items-center gap-3">
        <Button
          ref={reviewRef}
          variant="secondary"
          icon={FolderTree}
          onClick={() => setIsOpen(true)}
        >
          {t("action-organize-roms")}
        </Button>
        {undo.data && (
          <Button
            variant="ghost"
            icon={Undo2}
            className="fade-in"
            isLoading={undoLast.isPending}
            onClick={() => undoLast.mutate()}
          >
            {t("action-undo-reorganize", {
              count: undo.data.game_count,
              when: formatRelativeTime(locale, undo.data.created_at),
            })}
          </Button>
        )}
        <span aria-live="polite" className={undoLast.isError ? "text-danger" : "text-fg-muted"}>
          {undoLast.isError && <span className="fade-in">{describeError(t, undoLast.error)}</span>}
          {undoLast.data && (
            <span className="fade-in">{t("reorganize-undone", { count: undoLast.data.done })}</span>
          )}
        </span>
      </div>
      <ReorganizeDialog isOpen={isOpen} onClose={() => setIsOpen(false)} />
    </div>
  );
}

export function ReorganizeDialog({ isOpen, onClose }: { isOpen: boolean; onClose: () => void }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const plan = useQuery({
    queryKey: keys.reorganizePlan,
    queryFn: api.planReorganization,
    enabled: isOpen,
  });
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [mode, setMode] = useState<TransferMode>("move");
  const apply = useMutation({
    mutationFn: () => api.applyReorganization([...selected], mode),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: keys.reorganizePlan });
      void client.invalidateQueries({ queryKey: keys.reorganizeUndo });
    },
  });

  // Every game starts selected each time a new plan arrives, before it is painted.
  useLayoutEffect(() => {
    if (plan.data) setSelected(new Set(plan.data.items.map((item) => item.source_id)));
  }, [plan.data]);

  const close = () => {
    apply.reset();
    onClose();
  };
  const count = selected.size;

  return (
    <Dialog
      isOpen={isOpen}
      title={t("reorganize-title")}
      closeLabel={t("action-cancel")}
      onClose={close}
      size="lg"
      footer={
        apply.isSuccess ? (
          <Button variant="secondary" data-autofocus onClick={close}>
            {t("action-done")}
          </Button>
        ) : (
          <>
            <Button variant="ghost" onClick={close}>
              {t("action-cancel")}
            </Button>
            <Button
              variant="secondary"
              icon={FolderCheck}
              isLoading={apply.isPending}
              disabled={count === 0}
              onClick={() => apply.mutate()}
            >
              {mode === "move"
                ? t("action-move-games", { count })
                : t("action-copy-games", { count })}
            </Button>
          </>
        )
      }
    >
      {plan.isPending && <Skeleton className="h-48" />}
      {plan.isLoadingError && <QueryError error={plan.error} onRetry={() => void plan.refetch()} />}
      {apply.isSuccess && (
        <p aria-live="polite" className="fade-in text-fg">
          {t("reorganize-result", { done: apply.data.done, failed: apply.data.failed })}
        </p>
      )}
      {plan.data && !apply.isSuccess && (
        <PlanBody
          plan={plan.data}
          selected={selected}
          onToggle={(sourceId, isChecked) =>
            setSelected((current) => {
              const next = new Set(current);
              if (isChecked) next.add(sourceId);
              else next.delete(sourceId);
              return next;
            })
          }
          mode={mode}
          onModeChange={setMode}
        />
      )}
      {apply.isError && (
        <p role="alert" className="reveal-in mt-3 text-danger">
          {describeError(t, apply.error)}
        </p>
      )}
    </Dialog>
  );
}

/** A folder as seen from its library folder, which is the same for both paths. */
function insideLibrary(folder: string, library: string): string {
  if (!folder.startsWith(library)) return folder;
  const rest = folder.slice(library.length).replace(/^[\\/]+/, "");
  return rest.length > 0 ? rest : ".";
}

function PlanBody({
  plan,
  selected,
  onToggle,
  mode,
  onModeChange,
}: {
  plan: ReorganizePlan;
  selected: Set<number>;
  onToggle: (sourceId: number, isChecked: boolean) => void;
  mode: TransferMode;
  onModeChange: (mode: TransferMode) => void;
}) {
  const { locale, t } = useI18n();
  if (plan.items.length === 0 && plan.skipped.length === 0) {
    return <EmptyState icon={FolderCheck} title={t("reorganize-empty")} />;
  }
  const totalBytes = plan.items
    .filter((item) => selected.has(item.source_id))
    .reduce((sum, item) => sum + item.size_bytes, 0);

  return (
    <div className="fade-in flex flex-col gap-4">
      {plan.items.length > 0 && (
        <>
          <Field label={t("reorganize-mode")}>
            {(id) => (
              <Select
                id={id}
                value={mode}
                onChange={(value) => onModeChange(value as TransferMode)}
                options={[
                  { value: "move", label: t("reorganize-mode-move") },
                  { value: "copy", label: t("reorganize-mode-copy") },
                ]}
              />
            )}
          </Field>
          <p className="text-fg-muted text-sm tabular-nums">
            {t("reorganize-summary", {
              count: selected.size,
              size: formatBytes(locale, totalBytes),
            })}
          </p>
          <ul className="flex max-h-96 flex-col gap-2 overflow-y-auto">
            {plan.items.map((item) => (
              <li key={item.source_id} className="rounded-md border border-border bg-surface p-3">
                <Checkbox
                  checked={selected.has(item.source_id)}
                  onChange={(isChecked) => onToggle(item.source_id, isChecked)}
                  label={
                    <span className="flex flex-wrap items-center gap-2">
                      <span className="truncate">{item.title}</span>
                      <Badge>{platformLabel(t, item.platform)}</Badge>
                      <span className="text-fg-subtle text-xs tabular-nums">
                        {t("reorganize-item-size", {
                          count: item.files.length,
                          size: formatBytes(locale, item.size_bytes),
                        })}
                      </span>
                    </span>
                  }
                  description={
                    <span className="mt-1 grid grid-cols-[auto_minmax(0,1fr)] gap-x-3 font-mono text-xs">
                      <span className="font-sans">{t("reorganize-from")}</span>
                      <span className="truncate" title={item.from_folder}>
                        {insideLibrary(item.from_folder, item.library_folder)}
                      </span>
                      <span className="font-sans">{t("reorganize-to")}</span>
                      <span className="truncate" title={item.target_folder}>
                        {insideLibrary(item.target_folder, item.library_folder)}
                      </span>
                    </span>
                  }
                />
              </li>
            ))}
          </ul>
        </>
      )}
      {plan.skipped.length > 0 && (
        <div className="flex flex-col gap-2">
          <p className="flex items-center gap-2 text-warning text-sm">
            <CircleAlert aria-hidden size={16} />
            {t("reorganize-skipped", { count: plan.skipped.length })}
          </p>
          <ul className="flex flex-col gap-1 text-fg-subtle text-sm">
            {plan.skipped.map((skipped) => (
              <li key={skipped.path} className="truncate">
                {skipped.title}: {t(`reorganize-skip-${skipped.reason}`)}
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}
