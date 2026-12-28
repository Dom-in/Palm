import { useState } from "react";
import { api, type Made } from "../api";
import { Button, Modal } from "../ui";
import { t, tr } from "../i18n";
import { crashDraft, FILES } from "./Report";

/** Asked once: whether Palm may send crash reports by itself. Settings, About Palm changes the answer. */
export function CrashReports({ onAnswer }: { onAnswer: (yes: boolean) => void }) {
  const [made, setMade] = useState<Made | null>(null);
  const [error, setError] = useState("");
  return (
    <Modal
      title={t("Help fix crashes?")}
      glass
      locked
      onClose={() => onAnswer(false)}
      foot={
        <>
          <Button onClick={() => onAnswer(false)}>{t("No thanks")}</Button>
          <Button onClick={() => onAnswer(true)}>{t("Yes, send crash reports")}</Button>
        </>
      }
    >
      <div className="report-step">
        <p>{t("When the game or Palm crashes, Palm can send a report to its developer by itself. That never happens without your yes.")}</p>
        <p>{t("It holds the crash report, the logs of Palm and VISE, your mods and runners, your Windows version, memory, Palm settings and folder paths. User names, email addresses and passwords are removed where Palm recognises them. Saves, screenshots and mod files are never sent.")}</p>
        <p>{t("Reports go to a private inbox at Cloudflare that only Palm's developer can read, and are deleted after about 30 days. You can change your answer at any time under Settings, About Palm.")}</p>
        <details onToggle={(e) => e.currentTarget.open && !made && void api.reportMake(crashDraft("The game crashed"), []).then(setMade, (x) => setError(String(x)))}>
          <summary>{t("Show an example report")}</summary>
          <p className="soft">{t("Made from this PC just now. It is not sent.")}</p>
          {error && <p className="bad-text" role="alert">{tr(error)}</p>}
          <ul className="report-files shown">
            {Object.entries(made?.files ?? {}).map(([name, body]) => (
              <li key={name}>
                <details>
                  <summary>
                    <b>{name}</b> <small>{t(FILES[name] ?? name)}</small>
                  </summary>
                  <pre className="log snippet" tabIndex={0} aria-label={name}>
                    {body}
                  </pre>
                </details>
              </li>
            ))}
          </ul>
        </details>
      </div>
    </Modal>
  );
}
