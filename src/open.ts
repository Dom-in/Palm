/** VITE_OPEN points a test build at a server on this PC. */
const SERVER: string = import.meta.env.VITE_OPEN ?? "wss://palm-modpacks.palm-mods.workers.dev/v1/open";

/** Keep one connection to the server for as long as Palm is open: the server counts these. Calls `show` with their
 *  number, and with 0 while it is not known. Returns how to stop. */
export function stayCounted(show: (n: number) => void) {
  let ws: WebSocket | null = null;
  let answered = false;
  const leave = () => {
    const old = ws;
    ws = null;
    old?.close();
    show(0);
  };
  const join = () => {
    const mine = (ws = new WebSocket(SERVER));
    answered = false;
    mine.onmessage = (e) => {
      if (ws !== mine) return;
      answered = true;
      show(Number(e.data) || 0);
    };
    mine.onclose = () => ws === mine && leave();
  };
  join();
  const every = setInterval(() => {
    // No answer in a whole minute: after sleep, a connection can look open and be dead.
    if (ws && !answered) leave();
    if (!ws) return join();
    answered = false;
    ws.send("");
  }, 60_000);
  return () => {
    clearInterval(every);
    leave();
  };
}
