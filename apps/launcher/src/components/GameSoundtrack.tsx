import type { Track } from "@patina/bindings/Track";
import { Button, IconButton, Progress, Skeleton } from "@patina/ui";
import { useQuery } from "@tanstack/react-query";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Music, Pause, Play, SkipBack, SkipForward } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { api, fileUrl } from "../lib/ipc";
import { keys } from "../lib/queries";
import { SwapLabel } from "../shell/motion";
import { QueryError } from "./ErrorMessage";

const SECONDS_PER_MINUTE = 60;
/** Matches `TRACK_SCHEME` in the backend. */
const TRACK_SCHEME = "patina-track";

function trackUrl(track: Track): string {
  if (track.stream_id) return convertFileSrc(track.stream_id, TRACK_SCHEME);
  return fileUrl(track.path) ?? "";
}

function clock(seconds: number): string {
  if (!Number.isFinite(seconds)) return "0:00";
  const whole = Math.floor(seconds);
  return `${Math.floor(whole / SECONDS_PER_MINUTE)}:${String(whole % SECONDS_PER_MINUTE).padStart(2, "0")}`;
}

/** Plays the game's soundtrack from this PC, or streams it from the Depot. */
export function GameSoundtrack({ gameId }: { gameId: string }) {
  const { t } = useI18n();
  const tracks = useQuery({
    queryKey: keys.soundtrack(gameId),
    queryFn: () => api.getSoundtrack(gameId),
  });
  const audio = useRef<HTMLAudioElement>(null);
  const [index, setIndex] = useState<number | null>(null);
  const [isPlaying, setIsPlaying] = useState(false);
  const [position, setPosition] = useState({ current: 0, duration: 0 });
  const [playError, setPlayError] = useState(false);

  const list = tracks.data ?? [];
  const track = index === null ? null : list[index];

  useEffect(() => {
    const element = audio.current;
    if (!element || !track) return;
    element.src = trackUrl(track);
    element.play().then(
      () => setPlayError(false),
      () => setPlayError(true),
    );
  }, [track]);

  // Leaving the game page stops the music.
  useEffect(() => () => audio.current?.pause(), []);

  if (tracks.isPending) return <Skeleton className="h-16" />;
  if (tracks.isLoadingError) {
    return <QueryError error={tracks.error} onRetry={() => void tracks.refetch()} />;
  }
  if (list.length === 0) {
    return <p className="fade-in text-fg-muted">{t("soundtrack-empty")}</p>;
  }

  const play = (next: number) => setIndex((next + list.length) % list.length);
  const toggle = () => {
    const element = audio.current;
    if (!element) return;
    if (index === null) {
      play(0);
    } else if (element.paused) {
      void element.play();
    } else {
      element.pause();
    }
  };

  return (
    <div className="fade-in flex flex-col gap-3">
      {/* biome-ignore lint/a11y/useMediaCaption: music has no words to caption. */}
      <audio
        ref={audio}
        onPlay={() => setIsPlaying(true)}
        onPause={() => setIsPlaying(false)}
        onEnded={() =>
          index !== null && index + 1 < list.length ? play(index + 1) : setIndex(null)
        }
        onTimeUpdate={(event) =>
          setPosition({
            current: event.currentTarget.currentTime,
            duration: event.currentTarget.duration,
          })
        }
        onError={() => setPlayError(true)}
      />
      <div className="flex items-center gap-2">
        <IconButton
          icon={SkipBack}
          label={t("soundtrack-previous")}
          disabled={index === null}
          onClick={() => index !== null && play(index - 1)}
        />
        <Button variant="secondary" icon={isPlaying ? Pause : Play} onClick={toggle}>
          <SwapLabel
            isSwapped={isPlaying}
            label={t("soundtrack-play")}
            swapped={t("soundtrack-pause")}
          />
        </Button>
        <IconButton
          icon={SkipForward}
          label={t("soundtrack-next")}
          disabled={index === null}
          onClick={() => index !== null && play(index + 1)}
        />
        {track && (
          <span key={index} className="fade-in min-w-0 flex-1 truncate text-fg">
            {track.title}
            <span className="ml-2 text-fg-muted text-sm tabular-nums">
              {clock(position.current)} / {clock(position.duration)}
            </span>
          </span>
        )}
      </div>
      {/* The bar's room is always there, so the list below does not jump at the first track. */}
      <div className="h-1.5">
        {track && (
          // Keyed by track: the bar starts over instead of running backwards.
          <div key={index} className="fade-in">
            <Progress
              value={position.duration ? position.current / position.duration : 0}
              label={t("soundtrack-progress")}
            />
          </div>
        )}
      </div>
      {playError && (
        <p role="alert" className="reveal-in text-danger">
          {t("soundtrack-cannot-play")}
        </p>
      )}
      <ol className="flex max-h-64 flex-col overflow-y-auto rounded-md border border-border">
        {list.map((item, position) => (
          <li key={item.stream_id ?? item.path ?? item.title}>
            <button
              type="button"
              aria-current={position === index ? "true" : undefined}
              onClick={() => play(position)}
              className={
                position === index
                  ? "flex w-full items-center gap-3 px-3 py-2 text-left text-accent outline-none transition-colors duration-(--duration-fast) ease-standard focus-visible:ring-2 focus-visible:ring-focus"
                  : "flex w-full items-center gap-3 px-3 py-2 text-left text-fg outline-none transition-colors duration-(--duration-fast) ease-standard hover:bg-surface-hover focus-visible:ring-2 focus-visible:ring-focus"
              }
            >
              <Music aria-hidden size={14} className="shrink-0 text-fg-muted" />
              <span className="w-6 shrink-0 text-fg-muted text-sm tabular-nums">
                {position + 1}
              </span>
              <span className="truncate">{item.title}</span>
            </button>
          </li>
        ))}
      </ol>
    </div>
  );
}
