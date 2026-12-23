import type { ComboAction } from "@patina/bindings/ComboAction";
import type { HotkeyCombos } from "@patina/bindings/HotkeyCombos";
import type { PadButton } from "@patina/bindings/PadButton";
import { Field, Select, Skeleton, Switch } from "@patina/ui";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api } from "../lib/ipc";
import { keys } from "../lib/queries";
import { describeError, QueryError } from "./ErrorMessage";

export const BUTTONS: PadButton[] = [
  "back",
  "start",
  "guide",
  "south",
  "east",
  "west",
  "north",
  "left_shoulder",
  "right_shoulder",
  "left_trigger",
  "right_trigger",
  "left_stick",
  "right_stick",
  "dpad_up",
  "dpad_down",
  "dpad_left",
  "dpad_right",
];
const ACTIONS: ComboAction[] = ["quit", "save_state", "load_state", "screenshot"];
/** Fixed slots, so each has a stable key. */
const SLOT_INDEXES = [0, 1, 2] as const;
const SLOTS = SLOT_INDEXES.length;
const NONE = "none";

/** Every combo is off or has the two buttons it needs. */
export function isComplete(combos: HotkeyCombos): boolean {
  return ACTIONS.every((action) => combos[action].length !== 1);
}

/** One row per action, each with up to three buttons pressed together. */
export function ComboEditor({
  combos,
  onChange,
  isDisabled = false,
}: {
  combos: HotkeyCombos;
  onChange: (combos: HotkeyCombos) => void;
  isDisabled?: boolean;
}) {
  const { t } = useI18n();
  const buttonOptions = [
    { value: NONE, label: t("combo-button-none") },
    ...BUTTONS.map((button) => ({ value: button, label: t(`pad-button-${button}`) })),
  ];
  return (
    <div className="flex flex-col gap-4">
      {ACTIONS.map((action) => {
        const buttons = combos[action];
        const setSlot = (slot: number, value: string) => {
          const next = Array.from({ length: SLOTS }, (_, index) =>
            index === slot ? value : (buttons[index] ?? NONE),
          ).filter((button): button is PadButton => button !== NONE);
          onChange({ ...combos, [action]: next });
        };
        return (
          <fieldset key={action} className="flex flex-col gap-2" disabled={isDisabled}>
            <legend className="text-fg">{t(`combo-${action}`)}</legend>
            <div className="grid grid-cols-3 gap-2">
              {SLOT_INDEXES.map((slot) => (
                <Field key={slot} label={t("combo-button", { number: slot + 1 })}>
                  {(id) => (
                    <Select
                      id={id}
                      value={buttons[slot] ?? NONE}
                      onChange={(value) => setSlot(slot, value)}
                      options={buttonOptions}
                      disabled={isDisabled || (slot > 0 && buttons.length < slot)}
                    />
                  )}
                </Field>
              ))}
            </div>
            {buttons.length === 0 && <p className="text-fg-subtle text-sm">{t("combo-off")}</p>}
            {buttons.length === 1 && (
              <p className="text-fg-muted text-sm">{t("combo-needs-two")}</p>
            )}
          </fieldset>
        );
      })}
      <p className="text-fg-muted text-sm">{t("combo-help")}</p>
    </div>
  );
}

/** The game's own combos, or the ones in settings. */
export function GameControllerCombos({ gameId }: { gameId: string }) {
  const combos = useQuery({
    queryKey: keys.controllerCombos(gameId),
    queryFn: () => api.getControllerCombos(gameId),
  });
  if (combos.isPending) return <Skeleton className="h-48" />;
  if (combos.isLoadingError) {
    return <QueryError error={combos.error} onRetry={() => void combos.refetch()} />;
  }
  // The form restarts from the saved value after each save.
  return (
    // The fade is out here, so it does not replay with the form.
    <div className="fade-in">
      <CombosForm
        key={JSON.stringify(combos.data.game)}
        gameId={gameId}
        global={combos.data.global}
        game={combos.data.game}
      />
    </div>
  );
}

function CombosForm({
  gameId,
  global,
  game,
}: {
  gameId: string;
  global: HotkeyCombos;
  game: HotkeyCombos | null;
}) {
  const { t } = useI18n();
  const client = useQueryClient();
  const [draft, setDraft] = useState<HotkeyCombos>(game ?? global);
  const save = useMutation({
    mutationFn: (next: HotkeyCombos | null) => api.saveGameControllerCombos(gameId, next),
    onSuccess: () => client.invalidateQueries({ queryKey: keys.controllerCombos(gameId) }),
  });
  const hasOwn = game !== null;
  return (
    <div className="flex max-w-xl flex-col gap-4">
      <Switch
        label={t("combo-game-own")}
        description={t("combo-game-own-hint")}
        checked={hasOwn}
        onChange={(checked) => save.mutate(checked ? draft : null)}
      />
      <ComboEditor
        combos={hasOwn ? draft : global}
        isDisabled={!hasOwn || save.isPending}
        onChange={(next) => {
          setDraft(next);
          if (isComplete(next)) save.mutate(next);
        }}
      />
      {save.isError && (
        <p role="alert" className="text-danger">
          {describeError(t, save.error)}
        </p>
      )}
    </div>
  );
}
