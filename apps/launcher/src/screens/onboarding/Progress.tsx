import { CARTRIDGE, cx } from "@patina/ui";
import { useI18n } from "../../i18n/I18nProvider";
import { STEP_ORDER, type StepId } from "./stage";
import "./onboarding.css";

/** The cartridge's own box in the logo's grid, with room for the outline. */
const PIP_VIEWBOX = "46 14 164 228";
const PIP_HEIGHT = 13;
const PIP_WIDTH = (PIP_HEIGHT * 164) / 228;

/** Five small cartridges, one per step: done, current, still to come. */
export function Progress({ step }: { step: StepId }) {
  const { t } = useI18n();
  // The welcome is a title card, not a task to count down.
  if (step === "welcome") return null;
  const current = STEP_ORDER.indexOf(step);
  return (
    <div
      role="img"
      aria-label={t("onboarding-progress", { current: current + 1, total: STEP_ORDER.length })}
      className="progress-in pointer-events-none absolute inset-x-0 bottom-6 flex justify-center gap-3"
    >
      {STEP_ORDER.map((id, index) => (
        <svg
          key={id}
          aria-hidden
          viewBox={PIP_VIEWBOX}
          width={PIP_WIDTH}
          height={PIP_HEIGHT}
          overflow="visible"
          className={cx("progress-pip", index === current && "progress-pip-current")}
        >
          {/* Three layers cross-fading, since only opacity may animate. */}
          <path
            d={CARTRIDGE}
            className="progress-layer fill-none stroke-fg-subtle"
            strokeWidth={18}
            opacity={index > current ? 1 : 0}
          />
          <path
            d={CARTRIDGE}
            className="progress-layer fill-fg-subtle"
            opacity={index < current ? 1 : 0}
          />
          <path
            d={CARTRIDGE}
            className="progress-layer fill-brand"
            opacity={index === current ? 1 : 0}
          />
        </svg>
      ))}
    </div>
  );
}
