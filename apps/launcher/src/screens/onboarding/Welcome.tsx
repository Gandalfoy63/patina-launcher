import { BrandText, isMotionReduced, waitForMotion } from "@patina/ui";
import { type CSSProperties, useEffect, useRef, useState } from "react";
import { useI18n } from "../../i18n/I18nProvider";
import { ArrowButton } from "./ArrowButton";
import { PLACEMENTS, type StepProps, useStageLogo } from "./stage";
import "./onboarding.css";

/** The logo's intro (1.6 s) plays alone, then the words rise above it. */
const WORDS_DELAY_MS = 1700;
/** The button comes up while the last words settle. */
const BUTTON_DELAY_MS = 2150;
/** "atina" has sunk by then (five letters, 260 ms each, 40 ms apart), so the mark can leave. */
const NAME_SINK_MS = 440;
/** Big, but under the logo's own letters (62 px), which stay the loudest thing here. */
const WORDS_X_HEIGHT = 44;

/** Step 1: "welcome to" over the logo, and one button. */
export function Welcome({ phase, onNext }: StepProps) {
  const { t } = useI18n();
  const { setLogo } = useStageLogo();
  const [isButtonShown, setIsButtonShown] = useState(isMotionReduced);
  const [isStarting, setIsStarting] = useState(false);
  const isLeaving = isStarting || phase === "exit";

  // Mounted late instead of hidden, so nothing invisible can be clicked.
  useEffect(() => {
    const timer = window.setTimeout(
      () => setIsButtonShown(true),
      isMotionReduced() ? 0 : BUTTON_DELAY_MS,
    );
    return () => window.clearTimeout(timer);
  }, []);

  const hasStarted = useRef(false);
  const start = async () => {
    if (hasStarted.current) return;
    hasStarted.current = true;
    setIsStarting(true);
    setLogo({ isWordHidden: true });
    await waitForMotion(NAME_SINK_MS);
    // The gather step takes over a logo that is already turning.
    setLogo({ placement: "center", motion: "spin" });
    onNext();
  };

  return (
    <div
      className="absolute inset-0"
      data-leaving={isLeaving || undefined}
      style={{ "--hero-half": `${PLACEMENTS.hero.size / 2}px` } as CSSProperties}
    >
      <h1 className="sr-only">{t("onboarding-welcome-label")}</h1>
      {/* The heading above already says it: the drawn words are for the eyes. */}
      <div aria-hidden className="welcome-words absolute inset-x-0 flex justify-center px-8">
        <BrandText
          text={t("onboarding-welcome-to")}
          ariaLabel={t("onboarding-welcome-label")}
          size={WORDS_X_HEIGHT}
          state={isLeaving ? "out" : "in"}
          delayMs={isLeaving ? 0 : WORDS_DELAY_MS}
        />
      </div>
      {isButtonShown && (
        <div className="welcome-button absolute inset-x-0 flex justify-center">
          <div className="welcome-button-in">
            <ArrowButton autoFocus onClick={() => void start()}>
              {t("action-get-started")}
            </ArrowButton>
          </div>
        </div>
      )}
    </div>
  );
}
