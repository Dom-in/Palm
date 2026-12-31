// "Servers" under Runners: the public servers of AmericasM, a multiplayer that is a program of its own.
import { useCallback, useEffect, useState } from "react";
import { RefreshCw, Search, X } from "lucide-react";
import { ago, api, type Server, type Servers as Answer } from "../api";
import { Button, Empty, useStore } from "../ui";
import { t, tr } from "../i18n";

const HOME = "https://americasm.tech";

function Row({ x, onJoin, why }: { x: Server; onJoin: () => void; /** Why nobody can join right now. */ why: string }) {
  const full = x.places > 0 && x.players >= x.places;
  return (
    <li>
      <div className="run-line">
        <span className={`dot ${x.players ? "ok" : ""}`} />
        <h2 className="server-name" title={x.name}>{x.name}</h2>
        {x.whitelist && (
          <span className="tag" title={t("Only players its owner let in can join")}>
            {t("Whitelist")}
          </span>
        )}
        {full && <span className="tag">{t("Full")}</span>}
        <span className="grow" />
        <span className="soft num" title={t("Players and places")}>
          {x.places ? `${x.players} / ${x.places}` : x.players}
        </span>
        <Button disabled={!!why || full} title={why || undefined} aria-label={t("Join {name}", { name: x.name })} onClick={onJoin}>
          {t("Join")}
        </Button>
      </div>
      {(x.about || x.tags.length > 0) && <p className="server-about soft">{[x.tags.join(", "), x.about].filter(Boolean).join(" · ")}</p>}
    </li>
  );
}

export function Servers() {
  const s = useStore();
  const [got, setGot] = useState<Answer | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [q, setQ] = useState("");
  const load = useCallback(async () => {
    setBusy(true);
    await api.servers().then(
      (x) => {
        setGot(x);
        setError("");
      },
      (e) => setError(String(e)),
    );
    setBusy(false);
  }, []);
  // Asked for when the page is opened, never before.
  useEffect(() => void load(), [load]);

  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  const shown = got?.servers.filter((x) => words.every((w) => `${x.name} ${x.about} ${x.tags.join(" ")}`.toLowerCase().includes(w))) ?? [];
  const why = !got?.installed ? t("AmericasM is not installed on this PC.") : s.boot.runner?.running ? t("Close the game first.") : "";
  return (
    <>
      <p className="soft">{t("Public servers of AmericasM, a multiplayer for GTA VI. It is a program of its own: Join opens it, and it starts the game with its own runner and settings, not with the ones set up in Palm.")}</p>
      {got && !got.installed && (
        <div className="note">
          <p>{t("AmericasM is not installed on this PC.")}</p>
          <Button onClick={() => void s.attempt(() => api.openUrl(HOME))}>{t("Open {name}", { name: "americasm.tech" })}</Button>
        </div>
      )}
      {got && (error || got.stale) && (
        <div className="note">
          <p>{error ? tr(error) : t("{source} cannot be reached. Showing the list from {when}.", { source: "AmericasM", when: ago(got.fetchedAt) })}</p>
        </div>
      )}
      {got ? (
        <>
          <div className="tools">
            <label className="search">
              <Search size={19} aria-hidden />
              <input value={q} maxLength={80} onChange={(e) => setQ(e.target.value)} placeholder={t("Search servers")} aria-label={t("Search servers")} />
              {q && (
                <button type="button" className="icon" aria-label={t("Clear search")} onClick={() => setQ("")}>
                  <X size={16} />
                </button>
              )}
            </label>
            <button type="button" className="icon box" aria-label={t("Refresh")} title={t("Refresh")} disabled={busy} onClick={() => void load()}>
              <RefreshCw size={18} className={busy ? "spin" : ""} />
            </button>
          </div>
          {shown.length ? (
            <ul className="panel run-list">
              {shown.map((x) => (
                <Row key={x.id} x={x} why={why} onJoin={() => void s.attempt(() => api.serverJoin(x.id), t("AmericasM opens and connects by itself."))} />
              ))}
            </ul>
          ) : got.servers.length ? (
            <Empty title={t("No servers match")} text={t("Try fewer or other words.")} />
          ) : (
            <Empty title={t("No servers right now")} text={t("AmericasM lists no public servers at the moment.")} />
          )}
        </>
      ) : error ? (
        <Empty title={t("The servers could not be loaded")} text={tr(error)}>
          <Button icon={<RefreshCw size={15} />} busy={busy} onClick={() => void load()}>
            {t("Try again")}
          </Button>
        </Empty>
      ) : (
        <p className="soft" role="status">
          {t("Loading the servers…")}
        </p>
      )}
    </>
  );
}
