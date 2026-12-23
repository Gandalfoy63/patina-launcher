import { cx, isMotionReduced } from "@patina/ui";
import { ArrowBigUp, CornerDownLeft, Delete } from "lucide-react";
import {
  type KeyboardEvent,
  type PointerEvent,
  type ReactNode,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { ButtonGlyph } from "../components/ButtonGlyph";
import { useT } from "../i18n/I18nProvider";
import { LONG_PRESS_EVENT, TEXT_ENTRY_EVENT } from "../lib/gamepad";
import { useGamepadAction } from "../lib/gamepadActions";
import { useGames } from "../lib/queries";

type TextField = HTMLInputElement | HTMLTextAreaElement;
type Layer = "letters" | "symbols";

const LETTER_ROWS = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.-"];
const SYMBOL_ROWS = ["1234567890", "@#&_+()/:;", '*"!?=%<>[]', "~^$\\|{},.-"];
/** French first: long press on a letter offers these. */
const ACCENTS: Record<string, string[]> = {
  a: ["à", "â", "æ", "ä"],
  c: ["ç"],
  e: ["é", "è", "ê", "ë"],
  i: ["î", "ï"],
  o: ["ô", "œ", "ö"],
  u: ["ù", "û", "ü"],
  y: ["ÿ"],
};
const MAX_SUGGESTIONS = 3;
const MIN_WORD_LENGTH = 3;
const POINTER_LONG_PRESS_MS = 500;

/** Sets a field's value so React's onChange sees it, as typing would. */
function setFieldValue(field: TextField, value: string, caret: number) {
  const prototype = Object.getPrototypeOf(field) as object;
  const setter = Object.getOwnPropertyDescriptor(prototype, "value")?.set;
  setter?.call(field, value);
  field.dispatchEvent(new Event("input", { bubbles: true }));
  // Number fields have no selection.
  if (field.type !== "number") field.setSelectionRange(caret, caret);
}

function caretOf(field: TextField): number {
  return field.type === "number" ? field.value.length : (field.selectionEnd ?? field.value.length);
}

function currentWord(text: string): string {
  return text.split(/\s/).at(-1) ?? "";
}

/** Words of the library's titles: what people type here is mostly game names. */
function useDictionary(): string[] {
  const games = useGames();
  return useMemo(() => {
    const words = new Set<string>();
    for (const game of games.data ?? []) {
      for (const word of game.title.split(/[^\p{L}\p{N}']+/u)) {
        if (word.length >= MIN_WORD_LENGTH) words.add(word);
      }
    }
    return [...words].sort((left, right) => left.localeCompare(right));
  }, [games.data]);
}

function suggest(dictionary: string[], prefix: string): string[] {
  if (prefix.length === 0) return [];
  const lower = prefix.toLocaleLowerCase();
  return dictionary
    .filter((word) => {
      const candidate = word.toLocaleLowerCase();
      return candidate.startsWith(lower) && candidate !== lower;
    })
    .slice(0, MAX_SUGGESTIONS);
}

/**
 * The on-screen keyboard of Big Picture and onboarding. A on a text field opens it docked at the
 * bottom; D-pad, stick, a trackpad or touch pick keys. Long press on a letter
 * offers its accents. X deletes, Y types a space, Start or B closes it and
 * gives focus back to the field. A real keyboard types into the field too.
 */
export function OnScreenKeyboard() {
  const t = useT();
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [field, setField] = useState<TextField | null>(null);
  const [text, setText] = useState("");
  const [layer, setLayer] = useState<Layer>("letters");
  const [isShifted, setIsShifted] = useState(false);
  const [accentsOf, setAccentsOf] = useState<string | null>(null);
  const suppressClick = useRef(false);
  /** The last characters came from a real keyboard: its Enter then submits. */
  const isTyping = useRef(false);
  const dictionary = useDictionary();
  const suggestions = suggest(dictionary, currentWord(text.slice(0, field ? caretOf(field) : 0)));

  useEffect(() => {
    const onTextEntry = (event: Event) => {
      const target = (event as CustomEvent<TextField>).detail;
      setField(target);
      setText(target.value);
      setLayer("letters");
      setAccentsOf(null);
      isTyping.current = false;
      dialogRef.current?.show();
      dialogRef.current?.querySelector<HTMLButtonElement>("[data-key]")?.focus();
    };
    window.addEventListener(TEXT_ENTRY_EVENT, onTextEntry);
    return () => window.removeEventListener(TEXT_ENTRY_EVENT, onTextEntry);
  }, []);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    const onLongPress = (event: Event) => {
      const key = (event.target as HTMLElement).dataset.key;
      if (key && ACCENTS[key]) setAccentsOf(key);
    };
    dialog.addEventListener(LONG_PRESS_EVENT, onLongPress);
    return () => dialog.removeEventListener(LONG_PRESS_EVENT, onLongPress);
  }, []);

  useEffect(() => {
    if (accentsOf) dialogRef.current?.querySelector<HTMLButtonElement>("[data-accent]")?.focus();
  }, [accentsOf]);

  const close = () => dialogRef.current?.close();
  const onClose = () => {
    field?.focus();
    setField(null);
    setAccentsOf(null);
  };

  const edit = (change: (before: string, after: string) => [string, string]) => {
    if (!field) return;
    const caret = caretOf(field);
    const [before, after] = change(field.value.slice(0, caret), field.value.slice(caret));
    setFieldValue(field, before + after, before.length);
    setText(field.value);
  };
  const type = (characters: string) => {
    edit((before, after) => [before + characters, after]);
    if (isShifted) setIsShifted(false);
  };
  const erase = () => edit((before, after) => [[...before].slice(0, -1).join(""), after]);
  const complete = (word: string) =>
    edit((before, after) => [
      `${before.slice(0, before.length - currentWord(before).length)}${word} `,
      after,
    ]);
  const submit = () => {
    close();
    field?.dispatchEvent(new globalThis.KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  };

  const isOpen = field !== null;
  useGamepadAction("x", t("osk-backspace"), erase, isOpen);
  useGamepadAction("y", t("osk-space"), () => type(" "), isOpen);
  useGamepadAction("start", t("osk-done"), close, isOpen);

  const onKeyDown = (event: KeyboardEvent) => {
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    const isCharacter = [...event.key].length === 1;
    if (isCharacter || event.key === "Backspace" || (event.key === "Enter" && isTyping.current)) {
      event.preventDefault();
      event.stopPropagation();
      if (isCharacter) edit((before, after) => [before + event.key, after]);
      else if (event.key === "Enter") submit();
      else erase();
      isTyping.current = true;
      return;
    }
    if (event.key.startsWith("Arrow")) isTyping.current = false;
    if (event.key !== "Escape") return;
    if (!accentsOf) {
      // Opened beside the page, not over it: Escape does not close it by itself.
      event.preventDefault();
      event.stopPropagation();
      close();
      return;
    }
    // Escape (or B) closes the accent row first, then the keyboard.
    event.preventDefault();
    event.stopPropagation();
    const letter = accentsOf;
    setAccentsOf(null);
    requestAnimationFrame(() =>
      dialogRef.current?.querySelector<HTMLButtonElement>(`[data-key="${letter}"]`)?.focus(),
    );
  };

  const pointerTimer = useRef<number | undefined>(undefined);
  const onPointerDown = (event: PointerEvent) => {
    const key = (event.target as HTMLElement).closest<HTMLElement>("[data-long-press]");
    if (!key) return;
    pointerTimer.current = window.setTimeout(() => {
      suppressClick.current = true;
      key.dispatchEvent(new CustomEvent(LONG_PRESS_EVENT, { bubbles: true }));
    }, POINTER_LONG_PRESS_MS);
  };
  const onPointerEnd = () => window.clearTimeout(pointerTimer.current);
  const press = (action: () => void) => () => {
    if (suppressClick.current) {
      suppressClick.current = false;
      return;
    }
    action();
  };

  const rows = layer === "letters" ? LETTER_ROWS : SYMBOL_ROWS;
  const display = (character: string) => (isShifted ? character.toLocaleUpperCase() : character);
  // Closed, it still shows for the time it slides away: the caret stays put.
  const caret = field ? caretOf(field) : text.length;

  return (
    <dialog
      ref={dialogRef}
      aria-label={t("osk-label")}
      onClose={onClose}
      onKeyDown={onKeyDown}
      onPointerDown={onPointerDown}
      onPointerUp={onPointerEnd}
      onPointerLeave={onPointerEnd}
      className="shell-keyboard fixed inset-x-0 top-auto bottom-0 z-50 m-0 w-full max-w-none border-border border-t bg-surface p-4 text-fg shadow-overlay"
    >
      <div className="mx-auto flex max-w-5xl flex-col gap-3">
        <p
          className="min-h-10 truncate rounded-md border border-border-strong bg-canvas px-3 py-2 text-fg"
          aria-live="polite"
        >
          {text.slice(0, caret)}
          <span aria-hidden className="text-accent">
            |
          </span>
          {text.slice(caret)}
        </p>
        <fieldset
          className={cx("flex min-h-12 gap-2 border-0 p-0", accentsOf && "list-in")}
          aria-label={t(accentsOf ? "osk-accents" : "osk-suggestions")}
        >
          {accentsOf
            ? ACCENTS[accentsOf]?.map((accent) => (
                <Key
                  key={accent}
                  data-accent
                  onClick={press(() => {
                    type(display(accent));
                    setAccentsOf(null);
                  })}
                >
                  {display(accent)}
                </Key>
              ))
            : suggestions.map((word) => (
                <Key key={word} isWide onClick={press(() => complete(word))}>
                  {word}
                </Key>
              ))}
        </fieldset>
        {rows.map((row) => (
          <div key={row} className="fade-in flex justify-center gap-2">
            {[...row].map((character) => (
              <Key
                key={character}
                data-key={character}
                data-long-press={ACCENTS[character] ? "" : undefined}
                onClick={press(() => type(display(character)))}
              >
                {display(character)}
              </Key>
            ))}
          </div>
        ))}
        <div className="flex justify-center gap-2">
          <Key
            isWide
            aria-pressed={isShifted}
            aria-label={t("osk-shift")}
            onClick={press(() => setIsShifted(!isShifted))}
          >
            <ArrowBigUp aria-hidden size={18} className={isShifted ? "text-accent" : undefined} />
          </Key>
          <Key isWide onClick={press(() => setLayer(layer === "letters" ? "symbols" : "letters"))}>
            {t(layer === "letters" ? "osk-symbols" : "osk-letters")}
          </Key>
          <Key isSpace onClick={press(() => type(" "))}>
            <span className="flex items-center gap-2">
              {t("osk-space")} <ButtonGlyph button="y" />
            </span>
          </Key>
          <Key isWide aria-label={t("osk-backspace")} onClick={press(erase)}>
            <span className="flex items-center gap-2">
              <Delete aria-hidden size={18} /> <ButtonGlyph button="x" />
            </span>
          </Key>
          <Key isWide aria-label={t("osk-enter")} onClick={press(submit)}>
            <CornerDownLeft aria-hidden size={18} />
          </Key>
          <Key isWide onClick={press(close)}>
            <span className="flex items-center gap-2">
              {t("osk-done")} <ButtonGlyph button="start" />
            </span>
          </Key>
        </div>
      </div>
    </dialog>
  );
}

type KeyProps = {
  children: ReactNode;
  onClick: () => void;
  isWide?: boolean;
  isSpace?: boolean;
  "aria-label"?: string;
  "aria-pressed"?: boolean;
  "data-key"?: string;
  "data-long-press"?: string;
  "data-accent"?: boolean;
};

const PRESS_MS = 140;

function Key({ children, isWide, isSpace, onClick, ...props }: KeyProps) {
  return (
    <button
      type="button"
      {...props}
      onClick={(event) => {
        // On the click itself: a controller never makes a button `:active`.
        if (!isMotionReduced()) {
          event.currentTarget.animate([{ transform: "scale(0.92)" }, {}], {
            duration: PRESS_MS,
            easing: "ease-out",
          });
        }
        onClick();
      }}
      className={cx(
        "flex h-12 items-center justify-center rounded-md bg-surface-raised px-3 text-fg hover:bg-surface-hover",
        isSpace ? "min-w-72 flex-1" : isWide ? "min-w-20" : "w-12",
      )}
    >
      {children}
    </button>
  );
}
