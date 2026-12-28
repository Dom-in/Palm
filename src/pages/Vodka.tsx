import { ArrowRightLeft, BadgeCheck, FolderCheck, Info } from "lucide-react";
import { Button, Link, Modal } from "../ui";
import { t } from "../i18n";

/** Others carry Vodka on under this name, and Palm supports it. As in runner.rs. */
export const CONTINUED = /[\\/]vodka[^\\/]*continued[^\\/]*\.exe$/i;
/** The original Vodka, which is discontinued. */
export const VODKA = /[\\/]vodka(?![^\\/]*continued)[^\\/]*\.exe$/i;
export const isVodka = (exe: string) => VODKA.test(exe);
const PAGE = "https://git.gtahub.st/ClemEsBot1/vodka-continued";

/** The original Vodka's end and what still works, in one place under Runners. */
export const VodkaNote = () => (
  <div className="note vodka-note">
    <p>
      <Info size={16} aria-hidden /> <b>{t("The original Vodka has been discontinued.")}</b>{" "}
      {t("Palm no longer officially maintains its support for it. You can still use a copy you have as a custom runner: press Set up beside Custom folder and choose the folder that holds vodka.exe. Your saves, backups and mods stay.")}
    </p>
  </div>
);

/** Shown once to everyone, until the button is pressed. */
export const VodkaWarning = ({ onClose }: { onClose: () => void }) => (
  <Modal
    wide
    locked
    title={t("Important")}
    onClose={onClose}
    foot={
      <Button kind="main" data-focus onClick={onClose}>
        {t("I understand")}
      </Button>
    }
  >
    <div className="unsafe giant good">
      <div className="unsafe-top">
        <i aria-hidden />
        <BadgeCheck size={92} strokeWidth={1.6} aria-hidden />
        <strong>{t("Palm now supports Vodka Continued")}</strong>
        <p>{t("It carries on from the original Vodka and works in Palm like Shadder, LMB and Suspect.")}</p>
      </div>
      <ul>
        <li>
          <FolderCheck size={26} aria-hidden />
          <b>{t("Set it up")}</b>
          <span>{t("Under Runners, press Set up beside Vodka Continued. If Palm does not find it, choose vodka-continued-launcher.exe.")}</span>
        </li>
        <li>
          <ArrowRightLeft size={26} aria-hidden />
          <b>{t("Take your mods along")}</b>
          <span>{t("Is the original Vodka set up in Palm? Open its details under Runners and press Copy mods.")}</span>
        </li>
        <li>
          <Info size={26} aria-hidden />
          <b>{t("The original stays discontinued")}</b>
          <span>{t("Palm no longer officially maintains its support for the original Vodka. Its saves, backups and mods stay, and a copy you have still works as a custom runner.")}</span>
        </li>
      </ul>
      <p>
        {t("Get Vodka Continued only from its own page:")} <Link url={PAGE}>{PAGE.slice(8)}</Link>
      </p>
    </div>
  </Modal>
);
