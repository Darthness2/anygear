import { useEffect, useRef, useState } from "react";

const reduceMotion = () =>
  typeof matchMedia !== "undefined" && matchMedia("(prefers-reduced-motion: reduce)").matches;

/**
 * Animates a displayed number toward `target`, so readouts glide instead of jumping.
 * Browsers pause animation frames in hidden or minimised windows, so a timer always lands the
 * final value even if no frame runs.
 */
export function useTween(target: number, duration = 260): number {
  const [shown, setShown] = useState(target);
  const from = useRef(target);
  useEffect(() => {
    if (reduceMotion() || document.hidden || from.current === target) {
      from.current = target;
      setShown(target);
      return;
    }
    const start = performance.now();
    const origin = from.current;
    let frame = 0;
    const tick = (now: number) => {
      const t = Math.min(1, (now - start) / duration);
      const eased = 1 - Math.pow(1 - t, 3);
      const value = origin + (target - origin) * eased;
      setShown(value);
      from.current = value;
      if (t < 1) frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    const land = window.setTimeout(() => {
      cancelAnimationFrame(frame);
      from.current = target;
      setShown(target);
    }, duration + 40);
    return () => {
      cancelAnimationFrame(frame);
      window.clearTimeout(land);
    };
  }, [target, duration]);
  return shown;
}
