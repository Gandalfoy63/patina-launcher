import { cx } from "@patina/ui";
import { useEffect, useRef, useState } from "react";
import { hasBeenShown, keepArtReady, noteShown, untilDrawable } from "../lib/artMemory";
import { useLoadedImage } from "../lib/useLoadedImage";
import "./game-motion.css";

/** The only gradient allowed: a scrim so text stays readable over art. */
function Scrim() {
  return (
    <div className="absolute inset-0 bg-gradient-to-t from-canvas via-canvas/40 to-transparent" />
  );
}

/**
 * A game page's art under its scrim: one layer, so neither shows without the
 * other. Out of sight until it can be drawn whole. `previous` is the art of
 * the game this one takes the place of: it stays below meanwhile.
 */
export function HeroArt({ src, previous = null }: { src: string; previous?: string | null }) {
  // On a return the art is just there. Else it fades in, on a layer it has from
  // the start: one made for the fade would be blank first.
  const [isStill] = useState(previous === null && hasBeenShown(src));
  const [isReady, setIsReady] = useState(isStill);
  const [isCovered, setIsCovered] = useState(previous === null);
  const isMounted = useRef(false);
  useEffect(() => {
    isMounted.current = true;
    keepArtReady(src);
    return () => {
      isMounted.current = false;
    };
  }, [src]);
  const reveal = async (image: HTMLImageElement) => {
    await untilDrawable(image);
    if (!isMounted.current) return;
    noteShown(src);
    setIsReady(true);
  };
  const loaded = useLoadedImage(src, (image) => void reveal(image));
  return (
    <div aria-hidden data-still-images className="absolute inset-0">
      {previous !== null && !isCovered && (
        <>
          <img src={previous} alt="" className="absolute inset-0 h-full w-full object-cover" />
          <Scrim />
        </>
      )}
      <div
        className={cx(
          "absolute inset-0",
          !isStill && "will-change-[opacity]",
          !isReady ? "opacity-0" : !isStill && "game-hero-art",
        )}
        onAnimationEnd={() => setIsCovered(true)}
      >
        <img
          {...loaded}
          src={src}
          alt=""
          decoding={isStill ? "sync" : "async"}
          className="h-full w-full object-cover"
          draggable={false}
          onError={() => setIsCovered(true)}
        />
        <Scrim />
      </div>
    </div>
  );
}
