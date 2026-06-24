/**
 * Break ring — plays the bundled school-bell clip when a break starts. The MP3
 * is imported so Vite fingerprints and bundles it (offline-first, no CDN). The
 * clip loops to fill `durationMs` and fades out at the end so it never cuts off
 * abruptly. Returns a stop function for cleanup.
 */
import bellUrl from "../assets/break-bell.mp3";

const VOLUME = 0.85;

/**
 * Play the break ring for `durationMs` (default 10s). Best-effort: if audio
 * can't start (autoplay policy, no device), it silently no-ops.
 */
export function playBreakRing(durationMs = 10_000): () => void {
  let audio: HTMLAudioElement;
  try {
    audio = new Audio(bellUrl);
  } catch {
    return () => {};
  }
  audio.loop = true; // repeat the bell until we stop it
  audio.volume = VOLUME;
  void audio.play().catch(() => {});

  const timers: number[] = [];

  // Fade out over the final 500ms instead of cutting hard.
  const fadeMs = 500;
  timers.push(
    window.setTimeout(() => {
      const steps = 10;
      let i = 0;
      const iv = window.setInterval(() => {
        i += 1;
        audio.volume = Math.max(0, VOLUME * (1 - i / steps));
        if (i >= steps) window.clearInterval(iv);
      }, fadeMs / steps);
      timers.push(iv);
    }, Math.max(0, durationMs - fadeMs)),
  );

  // Hard stop at the end.
  timers.push(
    window.setTimeout(() => {
      audio.pause();
      audio.currentTime = 0;
    }, durationMs),
  );

  return () => {
    timers.forEach((t) => window.clearTimeout(t));
    audio.pause();
  };
}
