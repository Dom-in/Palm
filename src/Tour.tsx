// A guided tour: the whole window dims except for the one thing being explained.
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ArrowLeft, ArrowRight, Check } from "lucide-react";
import { Button } from "./ui";
import { t } from "./i18n";

/** `at`: the `data-tour` mark of the element to show. */
export type Stop = { at: string; title: string; text: string };
type Box = { left: number; top: number; width: number; height: number };

const GAP = 16;
const EDGE = 12;
const keep = (n: number, most: number) => Math.max(EDGE, Math.min(n, most - EDGE));

/** Beside the element where there is room, else below, above, or over its lower edge. */
function spot(b: Box, w: number, h: number) {
  const [W, H] = [innerWidth, innerHeight];
  const [x, y] = [keep(b.left + b.width / 2 - w / 2, W - w), keep(b.top + b.height / 2 - h / 2, H - h)];
  if (b.left + b.width + GAP + w + EDGE <= W) return { left: b.left + b.width + GAP, top: y };
  if (b.top + b.height + GAP + h + EDGE <= H) return { left: x, top: b.top + b.height + GAP };
  if (b.top - GAP - h >= EDGE) return { left: x, top: b.top - GAP - h };
  if (b.left - GAP - w >= EDGE) return { left: b.left - GAP - w, top: y };
  return { left: x, top: H - h - EDGE };
}

export function Tour({ stops, onEnd }: { stops: Stop[]; /** Finished or skipped. */ onEnd: () => void }) {
  const ref = useRef<HTMLDialogElement>(null);
  const tip = useRef<HTMLDivElement>(null);
  const [n, setN] = useState(0);
  const [box, setBox] = useState<Box | null>(null);
  const [at, setAt] = useState({ left: 0, top: 0 });
  const stop = stops[n]!;
  const last = n === stops.length - 1;
  const next = () => (last ? onEnd() : setN(n + 1));

  // Shown as the browser's own modal: it lies above everything, title bar too, and keeps keys and clicks to itself.
  useLayoutEffect(() => {
    ref.current!.showModal();
    return () => ref.current?.close();
  }, []);
  useEffect(() => {
    document.querySelector(`[data-tour="${stop.at}"]`)?.scrollIntoView({ block: "center" });
    ref.current!.querySelector<HTMLElement>(".btn.main")?.focus();
  }, [stop.at]);
  // Followed frame by frame: the window may be resized, and the list behind may still be loading.
  useLayoutEffect(() => {
    let frame = 0;
    let was = "";
    const look = () => {
      frame = requestAnimationFrame(look);
      const el = document.querySelector(`[data-tour="${stop.at}"]`);
      const card = tip.current!;
      const r = el?.getBoundingClientRect();
      const [left, top] = r ? [Math.max(4, r.left - 6), Math.max(4, r.top - 6)] : [innerWidth / 2, innerHeight / 3];
      const b = r ? { left, top, width: Math.min(r.right + 6, innerWidth - 4) - left, height: Math.min(r.bottom + 6, innerHeight - 4) - top } : { left, top, width: 0, height: 0 };
      const now = [b.left, b.top, b.width, b.height, card.offsetWidth, card.offsetHeight, innerWidth, innerHeight].map(Math.round).join();
      if (now === was) return;
      was = now;
      setBox(b);
      setAt(spot(b, card.offsetWidth, card.offsetHeight));
    };
    look();
    return () => cancelAnimationFrame(frame);
  }, [stop.at]);

  return (
    <dialog
      ref={ref}
      className="guide tour"
      aria-labelledby="tour-title"
      aria-describedby="tour-text"
      onCancel={(e) => {
        e.preventDefault();
        onEnd();
      }}
      onKeyDown={(e) => {
        if (e.key === "ArrowRight" && !last) setN(n + 1);
        if (e.key === "ArrowLeft" && n) setN(n - 1);
      }}
    >
      {/* Pressing the thing itself goes on too, as the text asks to look at it. */}
      {box && <button type="button" className="guide-hole" tabIndex={-1} aria-hidden style={box} onClick={next} />}
      <div ref={tip} className="guide-tip" style={at}>
        <div className="tour-top">
          <div className="tour-dots" role="img" aria-label={t("Step {n} of {total}", { n: n + 1, total: stops.length })}>
            {stops.map((x, i) => (
              <i key={x.at} className={i < n ? "done" : i === n ? "now" : ""} />
            ))}
          </div>
          <small aria-hidden>{t("{n} of {total}", { n: n + 1, total: stops.length })}</small>
        </div>
        <div key={n} className="tour-say" aria-live="polite">
          <h2 id="tour-title">{t(stop.title)}</h2>
          <p id="tour-text">{t(stop.text)}</p>
        </div>
        <div className="row">
          {!last && (
            <Button kind="quiet" onClick={onEnd}>
              {t("Skip tutorial")}
            </Button>
          )}
          <span className="push" />
          <Button icon={<ArrowLeft size={15} />} disabled={!n} onClick={() => setN(n - 1)}>
            {t("Previous")}
          </Button>
          <Button kind="main" icon={last ? <Check size={15} /> : <ArrowRight size={15} />} onClick={next}>
            {last ? t("Finish") : t("Next")}
          </Button>
        </div>
      </div>
    </dialog>
  );
}
