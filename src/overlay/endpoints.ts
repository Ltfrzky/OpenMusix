/** Browser sources use the server that served the page; app origins use the configured port. */
export function overlayEndpoints(location: Pick<Location, "protocol" | "host" | "search">, appOrigin = false): { wsUrl: string; artBase: string } {
  const served = !appOrigin && (location.protocol === "http:" || location.protocol === "https:");
  const queryPort = new URLSearchParams(location.search).get("port") ?? "";
  const port = /^\d+$/.test(queryPort) && Number(queryPort) >= 1 && Number(queryPort) <= 65535 ? Number(queryPort) : 7878;
  const host = served ? location.host : `127.0.0.1:${port}`;
  const secure = served && location.protocol === "https:";
  return { wsUrl: `${secure ? "wss" : "ws"}://${host}/ws`, artBase: `${secure ? "https" : "http"}://${host}` };
}
