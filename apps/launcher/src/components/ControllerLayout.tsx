import type { ActionSet } from "@patina/bindings/ActionSet";
import type { Binding } from "@patina/bindings/Binding";
import type { BindingTarget } from "@patina/bindings/BindingTarget";
import type { ControllerLayout as Layout } from "@patina/bindings/ControllerLayout";
import type { GameLayout } from "@patina/bindings/GameLayout";
import type { GyroMode } from "@patina/bindings/GyroMode";
import type { MouseButton } from "@patina/bindings/MouseButton";
import type { PadButton } from "@patina/bindings/PadButton";
import type { RemapStatus } from "@patina/bindings/RemapStatus";
import type { SharedLayout } from "@patina/bindings/SharedLayout";
import {
  Badge,
  Button,
  buttonClasses,
  Dialog,
  EmptyState,
  Field,
  glideList,
  IconButton,
  Input,
  Select,
  Skeleton,
  Switch,
  Textarea,
} from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  CircleAlert,
  Download,
  Gamepad2,
  Plus,
  Save,
  Send,
  ThumbsDown,
  ThumbsUp,
  Trash2,
} from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { useI18n } from "../i18n/I18nProvider";
import { formatRelativeTime } from "../lib/format";
import { api } from "../lib/ipc";
import { keys, useDepotStatus } from "../lib/queries";
import { BUTTONS } from "./ControllerCombos";
import { describeError, QueryError } from "./ErrorMessage";
import { PressIconButton } from "./PressButton";

const KEY_NAMES = [
  ..."abcdefghijklmnopqrstuvwxyz0123456789",
  ...Array.from({ length: 12 }, (_, index) => `f${index + 1}`),
  "escape",
  "enter",
  "space",
  "tab",
  "backspace",
  "up",
  "down",
  "left",
  "right",
  "left_shift",
  "left_ctrl",
  "left_alt",
  "page_up",
  "page_down",
  "home",
  "end",
  "insert",
  "delete",
];
const TARGET_KINDS: BindingTarget["kind"][] = ["button", "keys", "mouse", "action_set", "disabled"];
const MOUSE_BUTTONS: MouseButton[] = ["left", "right", "middle"];
const GYRO_MODES: GyroMode[] = ["off", "mouse", "right_stick"];
/** Fixed steps: a slider is hard to set with a controller. */
const SENSITIVITIES = [25, 50, 75, 100, 150, 200, 300, 500];
const MAX_SETS = 4;
const NONE = "none";

function emptySet(name: string): ActionSet {
  return {
    name,
    bindings: [],
    gyro: { mode: "off", sensitivity: 100, hold: null, is_inverted_y: false },
  };
}

function defaultTarget(kind: BindingTarget["kind"]): BindingTarget {
  switch (kind) {
    case "button":
      return { kind, button: "south" };
    case "keys":
      return { kind, keys: ["escape"] };
    case "mouse":
      return { kind, button: "left" };
    case "action_set":
      return { kind, set: 0, is_held: true };
    case "disabled":
      return { kind };
  }
}

/** The controller section of a game page. */
export function ControllerLayoutSection({ gameId, gameKey }: { gameId: string; gameKey: string }) {
  const status = useQuery({ queryKey: keys.remapStatus, queryFn: api.getRemapStatus });
  const layout = useQuery({
    queryKey: keys.gameLayout(gameId),
    queryFn: () => api.getGameLayout(gameId),
  });
  const isLinked = useDepotStatus().data?.is_linked ?? false;
  if (status.isPending || layout.isPending) return <Skeleton className="h-48" />;
  if (status.isLoadingError) {
    return <QueryError error={status.error} onRetry={() => void status.refetch()} />;
  }
  if (layout.isLoadingError) {
    return <QueryError error={layout.error} onRetry={() => void layout.refetch()} />;
  }
  return (
    <div className="flex flex-col gap-6">
      <StatusNote status={status.data} />
      {layout.data ? (
        <LayoutEditor
          key={JSON.stringify(layout.data)}
          gameId={gameId}
          gameKey={gameKey}
          saved={layout.data}
          isLinked={isLinked}
        />
      ) : (
        <NoLayout gameId={gameId} />
      )}
      {isLinked && <SharedLayouts gameId={gameId} gameKey={gameKey} />}
    </div>
  );
}

function StatusNote({ status }: { status: RemapStatus }) {
  const { t } = useI18n();
  return (
    <div className="flex flex-col gap-2">
      {status.problem && (
        <p className="flex items-start gap-2 text-fg-muted text-sm">
          <CircleAlert aria-hidden size={16} className="mt-0.5 shrink-0 text-warning" />
          <span>{t(`remap-problem-${status.problem}`)}</span>
          {status.problem === "no_driver_chosen" && (
            <Link to="/settings?tab=emulators" className={buttonClasses("ghost", "sm")}>
              {t("remap-open-settings")}
            </Link>
          )}
        </p>
      )}
      {status.pads.length === 0 ? (
        <p className="text-fg-muted text-sm">{t("remap-no-pads")}</p>
      ) : (
        <p className="flex flex-wrap items-center gap-2 text-fg-muted text-sm">
          <Gamepad2 aria-hidden size={16} />
          {status.pads.map((pad) => (
            <Badge key={pad.name} tone="neutral">
              {pad.name}
            </Badge>
          ))}
        </p>
      )}
      {status.is_physical_pad_visible && (
        <p className="text-fg-muted text-sm">{t("remap-windows-both-pads")}</p>
      )}
    </div>
  );
}

function NoLayout({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const client = useQueryClient();
  const create = useMutation({
    mutationFn: () =>
      api.saveGameLayout(gameId, {
        title: t("remap-default-title"),
        layout: { sets: [emptySet(t("remap-set-default"))] },
        shared_from: null,
        is_enabled: true,
      }),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.gameLayout(gameId) }),
  });
  return (
    <EmptyState
      icon={Gamepad2}
      title={t("remap-empty")}
      description={t("remap-empty-hint")}
      action={
        <div className="flex flex-col items-center gap-2">
          <Button icon={Plus} isLoading={create.isPending} onClick={() => create.mutate()}>
            {t("remap-create")}
          </Button>
          {create.isError && (
            <p role="alert" className="text-danger">
              {describeError(t, create.error)}
            </p>
          )}
        </div>
      }
    />
  );
}

function LayoutEditor({
  gameId,
  gameKey,
  saved,
  isLinked,
}: {
  gameId: string;
  gameKey: string;
  saved: GameLayout;
  isLinked: boolean;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [draft, setDraft] = useState<GameLayout>(saved);
  const [setIndex, setSetIndex] = useState(0);
  const [isSharing, setIsSharing] = useState(false);
  const invalidate = () => client.invalidateQueries({ queryKey: keys.gameLayout(gameId) });
  const save = useMutation({
    mutationFn: (next: GameLayout | null) => api.saveGameLayout(gameId, next),
    onSuccess: invalidate,
  });
  const set = draft.layout.sets[setIndex] ?? draft.layout.sets[0];
  const changeLayout = (layout: Layout) => setDraft({ ...draft, layout });
  const changeSet = (next: ActionSet) =>
    changeLayout({
      sets: draft.layout.sets.map((current, index) => (index === setIndex ? next : current)),
    });
  const isChanged = JSON.stringify(draft) !== JSON.stringify(saved);
  if (!set) return null;

  return (
    <div className="flex max-w-3xl flex-col gap-4">
      <div className="flex flex-wrap items-end gap-3">
        <Field label={t("remap-title")} className="min-w-0 flex-1">
          {(id) => (
            <Input
              id={id}
              value={draft.title}
              maxLength={80}
              onChange={(event) => setDraft({ ...draft, title: event.target.value })}
            />
          )}
        </Field>
        <Switch
          label={t("remap-enabled")}
          checked={draft.is_enabled}
          onChange={(checked) => setDraft({ ...draft, is_enabled: checked })}
        />
      </div>

      <div className="flex flex-wrap items-end gap-2">
        <Field label={t("remap-set")} className="min-w-48">
          {(id) => (
            <Select
              id={id}
              value={String(setIndex)}
              onChange={(value) => setSetIndex(Number(value))}
              options={draft.layout.sets.map((current, index) => ({
                value: String(index),
                label: current.name,
              }))}
            />
          )}
        </Field>
        <Field label={t("remap-set-name")} className="min-w-48 flex-1">
          {(id) => (
            <Input
              id={id}
              value={set.name}
              maxLength={40}
              onChange={(event) => changeSet({ ...set, name: event.target.value })}
            />
          )}
        </Field>
        <Button
          icon={Plus}
          disabled={draft.layout.sets.length >= MAX_SETS}
          onClick={() => {
            changeLayout({
              sets: [
                ...draft.layout.sets,
                emptySet(t("remap-set-numbered", { number: draft.layout.sets.length + 1 })),
              ],
            });
            setSetIndex(draft.layout.sets.length);
          }}
        >
          {t("remap-set-add")}
        </Button>
        {draft.layout.sets.length > 1 && (
          <IconButton
            icon={Trash2}
            label={t("remap-set-remove")}
            onClick={() => {
              changeLayout({ sets: removeSet(draft.layout.sets, setIndex) });
              setSetIndex(0);
            }}
          />
        )}
      </div>

      <BindingList set={set} sets={draft.layout.sets} ownIndex={setIndex} onChange={changeSet} />
      <GyroFields set={set} onChange={changeSet} />

      {save.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, save.error)}
        </p>
      )}
      <div className="flex flex-wrap gap-2">
        <Button
          icon={Save}
          isLoading={save.isPending}
          disabled={!isChanged}
          onClick={() => save.mutate(draft)}
        >
          {t("action-save")}
        </Button>
        {isLinked && (
          <Button icon={Send} disabled={isChanged} onClick={() => setIsSharing(true)}>
            {t("remap-share")}
          </Button>
        )}
        <Button variant="danger" icon={Trash2} onClick={() => save.mutate(null)}>
          {t("remap-delete")}
        </Button>
      </div>
      <Dialog
        isOpen={isSharing}
        title={t("remap-share")}
        closeLabel={t("action-close")}
        onClose={() => setIsSharing(false)}
      >
        {isSharing && (
          <ShareForm gameId={gameId} gameKey={gameKey} onClose={() => setIsSharing(false)} />
        )}
      </Dialog>
    </div>
  );
}

/** Drops a set and points switches to it, or past it, at the right set. */
function removeSet(sets: ActionSet[], removed: number): ActionSet[] {
  return sets
    .filter((_, index) => index !== removed)
    .map((set) => ({
      ...set,
      bindings: set.bindings.flatMap((binding): Binding[] => {
        if (binding.to.kind !== "action_set") return [binding];
        if (binding.to.set === removed) return [];
        const target = binding.to.set > removed ? binding.to.set - 1 : binding.to.set;
        return [{ ...binding, to: { ...binding.to, set: target } }];
      }),
    }));
}

function BindingList({
  set,
  sets,
  ownIndex,
  onChange,
}: {
  set: ActionSet;
  sets: ActionSet[];
  ownIndex: number;
  onChange: (set: ActionSet) => void;
}) {
  const { t } = useI18n();
  const free = BUTTONS.filter((button) => !set.bindings.some((binding) => binding.from === button));
  const update = (index: number, binding: Binding) =>
    onChange({
      ...set,
      bindings: set.bindings.map((current, position) => (position === index ? binding : current)),
    });
  return (
    <fieldset className="flex flex-col gap-3 rounded-md border border-border p-3">
      <legend className="px-1 text-fg">{t("remap-bindings")}</legend>
      <p className="text-fg-muted text-sm">{t("remap-bindings-hint")}</p>
      {set.bindings.length > 0 && (
        // Keyed by set: another set's buttons are a new list, not moves in this one.
        <div key={ownIndex} ref={glideList} className="flex flex-col gap-3">
          {set.bindings.map((binding, index) => (
            <BindingRow
              key={binding.from}
              binding={binding}
              choices={[binding.from, ...free]}
              sets={sets}
              ownIndex={ownIndex}
              onChange={(next) => update(index, next)}
              onRemove={() =>
                onChange({
                  ...set,
                  bindings: set.bindings.filter((_, position) => position !== index),
                })
              }
            />
          ))}
        </div>
      )}
      <div>
        <Button
          icon={Plus}
          disabled={free.length === 0}
          onClick={() => {
            const from = free[0];
            if (from) {
              onChange({
                ...set,
                bindings: [...set.bindings, { from, to: { kind: "button", button: from } }],
              });
            }
          }}
        >
          {t("remap-binding-add")}
        </Button>
      </div>
    </fieldset>
  );
}

function BindingRow({
  binding,
  choices,
  sets,
  ownIndex,
  onChange,
  onRemove,
}: {
  binding: Binding;
  choices: PadButton[];
  sets: ActionSet[];
  ownIndex: number;
  onChange: (binding: Binding) => void;
  onRemove: () => void;
}) {
  const { t } = useI18n();
  const buttonOptions = (list: PadButton[]) =>
    list.map((button) => ({ value: button, label: t(`pad-button-${button}`) }));
  const otherSets = sets
    .map((set, index) => ({ value: String(index), label: set.name }))
    .filter((_, index) => index !== ownIndex);
  const kinds = TARGET_KINDS.filter((kind) => kind !== "action_set" || otherSets.length > 0);
  const to = binding.to;
  return (
    <div className="flex flex-wrap items-end gap-2">
      <Field label={t("remap-from")}>
        {(id) => (
          <Select
            id={id}
            value={binding.from}
            onChange={(value) => onChange({ ...binding, from: value as PadButton })}
            options={buttonOptions(choices)}
          />
        )}
      </Field>
      <Field label={t("remap-to")}>
        {(id) => (
          <Select
            id={id}
            value={to.kind}
            onChange={(value) => {
              const kind = value as BindingTarget["kind"];
              const target = defaultTarget(kind);
              const firstOther = otherSets[0];
              onChange({
                ...binding,
                to:
                  target.kind === "action_set" && firstOther
                    ? { ...target, set: Number(firstOther.value) }
                    : target,
              });
            }}
            options={kinds.map((kind) => ({ value: kind, label: t(`remap-kind-${kind}`) }))}
          />
        )}
      </Field>
      {to.kind === "button" && (
        <Field label={t("remap-target-button")}>
          {(id) => (
            <Select
              id={id}
              value={to.button}
              onChange={(value) =>
                onChange({ ...binding, to: { ...to, button: value as PadButton } })
              }
              options={buttonOptions(BUTTONS)}
            />
          )}
        </Field>
      )}
      {to.kind === "keys" &&
        [0, 1, 2].map((slot) => (
          <Field key={slot} label={t("remap-key", { number: slot + 1 })}>
            {(id) => (
              <Select
                id={id}
                value={to.keys[slot] ?? NONE}
                disabled={slot > 0 && to.keys.length < slot}
                onChange={(value) => {
                  const next = [0, 1, 2]
                    .map((index) => (index === slot ? value : (to.keys[index] ?? NONE)))
                    .filter((key) => key !== NONE);
                  onChange({
                    ...binding,
                    to: { ...to, keys: next.length > 0 ? next : ["escape"] },
                  });
                }}
                options={[
                  ...(slot > 0 ? [{ value: NONE, label: t("combo-button-none") }] : []),
                  ...KEY_NAMES.map((key) => ({ value: key, label: keyLabel(t, key) })),
                ]}
              />
            )}
          </Field>
        ))}
      {to.kind === "mouse" && (
        <Field label={t("remap-target-mouse")}>
          {(id) => (
            <Select
              id={id}
              value={to.button}
              onChange={(value) =>
                onChange({ ...binding, to: { ...to, button: value as MouseButton } })
              }
              options={MOUSE_BUTTONS.map((button) => ({
                value: button,
                label: t(`remap-mouse-${button}`),
              }))}
            />
          )}
        </Field>
      )}
      {to.kind === "action_set" && (
        <>
          <Field label={t("remap-target-set")}>
            {(id) => (
              <Select
                id={id}
                value={String(to.set)}
                onChange={(value) => onChange({ ...binding, to: { ...to, set: Number(value) } })}
                options={otherSets}
              />
            )}
          </Field>
          <Switch
            label={t("remap-set-held")}
            checked={to.is_held}
            onChange={(checked) => onChange({ ...binding, to: { ...to, is_held: checked } })}
          />
        </>
      )}
      <IconButton icon={Trash2} label={t("remap-binding-remove")} onClick={onRemove} />
    </div>
  );
}

function keyLabel(t: (id: string) => string, key: string): string {
  return key.length === 1 || /^f\d+$/.test(key) ? key.toUpperCase() : t(`remap-key-${key}`);
}

function GyroFields({ set, onChange }: { set: ActionSet; onChange: (set: ActionSet) => void }) {
  const { t } = useI18n();
  const gyro = set.gyro;
  const change = (patch: Partial<ActionSet["gyro"]>) =>
    onChange({ ...set, gyro: { ...gyro, ...patch } });
  return (
    <fieldset className="flex flex-col gap-3 rounded-md border border-border p-3">
      <legend className="px-1 text-fg">{t("remap-gyro")}</legend>
      <div className="flex flex-wrap items-end gap-2">
        <Field label={t("remap-gyro-mode")}>
          {(id) => (
            <Select
              id={id}
              value={gyro.mode}
              onChange={(value) => change({ mode: value as GyroMode })}
              options={GYRO_MODES.map((mode) => ({ value: mode, label: t(`remap-gyro-${mode}`) }))}
            />
          )}
        </Field>
        {gyro.mode !== "off" && (
          <>
            <Field label={t("remap-gyro-sensitivity")}>
              {(id) => (
                <Select
                  id={id}
                  value={String(gyro.sensitivity)}
                  onChange={(value) => change({ sensitivity: Number(value) })}
                  options={[...new Set([...SENSITIVITIES, gyro.sensitivity])]
                    .sort((first, second) => first - second)
                    .map((value) => ({ value: String(value), label: `${value} %` }))}
                />
              )}
            </Field>
            <Field label={t("remap-gyro-hold")}>
              {(id) => (
                <Select
                  id={id}
                  value={gyro.hold ?? NONE}
                  onChange={(value) =>
                    change({ hold: value === NONE ? null : (value as PadButton) })
                  }
                  options={[
                    { value: NONE, label: t("remap-gyro-always") },
                    ...BUTTONS.map((button) => ({
                      value: button,
                      label: t(`pad-button-${button}`),
                    })),
                  ]}
                />
              )}
            </Field>
            <Switch
              label={t("remap-gyro-invert")}
              checked={gyro.is_inverted_y}
              onChange={(checked) => change({ is_inverted_y: checked })}
            />
          </>
        )}
      </div>
    </fieldset>
  );
}

function ShareForm({
  gameId,
  gameKey,
  onClose,
}: {
  gameId: string;
  gameKey: string;
  onClose: () => void;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [notes, setNotes] = useState("");
  const share = useMutation({
    mutationFn: () => api.shareLayout(gameId, gameKey, notes),
    onSuccess: async () => {
      await client.invalidateQueries({ queryKey: keys.sharedLayouts(gameKey) });
      await client.invalidateQueries({ queryKey: keys.gameLayout(gameId) });
      onClose();
    },
  });
  return (
    <form
      className="flex flex-col gap-4"
      onSubmit={(event) => {
        event.preventDefault();
        share.mutate();
      }}
    >
      <p className="text-fg-muted text-sm">{t("remap-share-hint")}</p>
      <Field label={t("remap-share-notes")}>
        {(id) => (
          <Textarea
            id={id}
            value={notes}
            maxLength={1000}
            onChange={(event) => setNotes(event.target.value)}
            data-autofocus
          />
        )}
      </Field>
      {share.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, share.error)}
        </p>
      )}
      <div className="flex justify-end">
        <Button type="submit" icon={Send} isLoading={share.isPending}>
          {t("remap-share")}
        </Button>
      </div>
    </form>
  );
}

function SharedLayouts({ gameId, gameKey }: { gameId: string; gameKey: string }) {
  const { t } = useI18n();
  const layouts = useQuery({
    queryKey: keys.sharedLayouts(gameKey),
    queryFn: () => api.listSharedLayouts(gameKey),
  });
  return (
    <section aria-labelledby="shared-layouts-heading" className="flex max-w-3xl flex-col gap-3">
      <h3 id="shared-layouts-heading" className="font-semibold text-fg">
        {t("remap-shared")}
      </h3>
      {layouts.isPending ? (
        <Skeleton className="h-24" />
      ) : layouts.isLoadingError ? (
        <QueryError error={layouts.error} onRetry={() => void layouts.refetch()} />
      ) : layouts.data.length === 0 ? (
        <p className="text-fg-muted text-sm">{t("remap-shared-empty")}</p>
      ) : (
        <ul
          ref={glideList}
          className="fade-in flex flex-col divide-y divide-border rounded-md border border-border"
        >
          {layouts.data.map((layout) => (
            <SharedRow key={layout.id} gameId={gameId} gameKey={gameKey} layout={layout} />
          ))}
        </ul>
      )}
    </section>
  );
}

function SharedRow({
  gameId,
  gameKey,
  layout,
}: {
  gameId: string;
  gameKey: string;
  layout: SharedLayout;
}) {
  const { locale, t } = useI18n();
  const client = useQueryClient();
  const refresh = () => client.invalidateQueries({ queryKey: keys.sharedLayouts(gameKey) });
  const apply = useMutation({
    mutationFn: () => api.applySharedLayout(gameId, gameKey, layout.id),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.gameLayout(gameId) }),
  });
  const rate = useMutation({
    mutationFn: (isPositive: boolean | null) => api.rateSharedLayout(layout.id, isPositive),
    onSuccess: refresh,
  });
  const remove = useMutation({
    mutationFn: () => api.deleteSharedLayout(layout.id),
    onSuccess: refresh,
  });
  const vote = (isPositive: boolean) =>
    rate.mutate(layout.my_rating === isPositive ? null : isPositive);
  const error = apply.error ?? rate.error ?? remove.error;
  return (
    <li className="flex flex-col gap-2 p-3">
      <div className="flex flex-wrap items-center gap-3">
        <div className="min-w-0 flex-1">
          <p className="font-semibold text-fg">{layout.title}</p>
          <p className="text-fg-muted text-sm">
            {layout.is_mine
              ? t("remap-shared-mine")
              : t("remap-shared-by", { name: layout.author_name })}
            {" · "}
            {t(`controller-family-${layout.family}`)}
            {" · "}
            {formatRelativeTime(locale, layout.updated_at)}
          </p>
          {layout.notes && <p className="whitespace-pre-line text-fg text-sm">{layout.notes}</p>}
        </div>
        <div className="flex items-center gap-1">
          <PressIconButton
            icon={ThumbsUp}
            label={t("emulator-data-rate-up", { count: layout.positive })}
            isPressed={layout.my_rating === true}
            disabled={layout.is_mine}
            onClick={() => vote(true)}
          />
          <span className="text-fg-muted text-sm tabular-nums">{layout.positive}</span>
          <PressIconButton
            icon={ThumbsDown}
            label={t("emulator-data-rate-down", { count: layout.negative })}
            isPressed={layout.my_rating === false}
            disabled={layout.is_mine}
            onClick={() => vote(false)}
          />
          <span className="text-fg-muted text-sm tabular-nums">{layout.negative}</span>
        </div>
        {layout.is_mine && (
          <IconButton
            icon={Trash2}
            label={t("remap-shared-delete")}
            onClick={() => remove.mutate()}
          />
        )}
        <Button icon={Download} isLoading={apply.isPending} onClick={() => apply.mutate()}>
          {t("remap-shared-use")}
        </Button>
      </div>
      {error && (
        <p role="alert" className="text-danger">
          {describeError(t, error)}
        </p>
      )}
    </li>
  );
}
