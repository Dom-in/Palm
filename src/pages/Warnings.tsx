import { useEffect, useRef, useState } from "react";
import { ShieldAlert } from "lucide-react";
import { Button, Modal } from "../ui";
import { t } from "../i18n";

/** A word from the developer, shown once to everyone. The button wakes up after five seconds, so that it is read. */
export function WarningsNote({ onClose }: { onClose: () => void }) {
  const [left, setLeft] = useState(5);
  const foot = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!left) return foot.current?.querySelector("button")?.focus();
    const timer = setTimeout(() => setLeft(left - 1), 1000);
    return () => clearTimeout(timer);
  }, [left]);
  return (
    <Modal
      wide
      locked
      title={t("A word from the developer")}
      onClose={onClose}
      foot={
        <span ref={foot}>
          <Button kind="main" disabled={left > 0} onClick={onClose}>
            {left ? t("Continue in {n}", { n: left }) : t("Continue")}
          </Button>
        </span>
      }
    >
      <div className="unsafe giant good">
        <div className="unsafe-top">
          <i aria-hidden />
          <ShieldAlert size={92} strokeWidth={1.6} aria-hidden />
          <strong>{t("About virus warnings on mods")}</strong>
        </div>
        <div className="letter">
          <p>{t("Hey Palm users, I want to talk about the issue with virus warnings. As some of you may have noticed, a good chunk of GTA 6 mods for some reason use an .exe, which in my opinion seems stupid and just an easy way to flag your mods, which you would think you WOULDN'T want happening.")}</p>
          <p>{t("Anyways, I have done about everything I can to reduce warnings, but I'm not going to bypass Windows Security or tell you how to do that. That's something you can do on your own, and you take the risk.")}</p>
          <p>{t("I still don't think you should download any mod that has a program, but you can if you really trust the author.")}</p>
          <p>{t("Have a good day/night, Palm users, and thank you for all the support!")}</p>
        </div>
      </div>
    </Modal>
  );
}
