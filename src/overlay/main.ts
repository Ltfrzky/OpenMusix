import "@fontsource-variable/inter";
import "@fontsource-variable/outfit";
import "@fontsource-variable/lora";
import { mount } from "svelte";
import { overlayEndpoints } from "./endpoints";
import OverlayApp from "./OverlayApp.svelte";
import type { Mode } from "../lib/types";

const params = new URLSearchParams(location.search);
const m = params.get("mode");
const pinnedMode: Mode | undefined = m === "focus" || m === "widget" ? m : undefined;
const float = params.get("float") === "1";
const endpoints = overlayEndpoints(location);

mount(OverlayApp, {
  target: document.getElementById("app")!,
  props: { ...endpoints, pinnedMode, float },
});
