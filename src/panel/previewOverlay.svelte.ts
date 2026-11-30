import { mount, unmount } from "svelte";
import type { Mode, Snapshot } from "../lib/types";
import Overlay from "../overlay/Overlay.svelte";

interface PreviewProps { snapshot: Snapshot | null; mode: Mode; artBase: string }

/** Keep user selectors inside the preview. Document font faces stay available;
 * mirror stylesheet links/text so extracted production CSS and Vite updates also
 * reach the shadow tree. Never copy user CSS back into the document.
 */
export function previewOverlay(node: HTMLElement, initial: PreviewProps) {
  const root = node.attachShadow({ mode: "open" });
  const builtins = node.ownerDocument.createElement("div");
  builtins.hidden = true;
  root.appendChild(builtins);
  let fingerprint = "";
  const syncStyles = () => {
    const styles = [...node.ownerDocument.head.querySelectorAll('style, link[rel="stylesheet"]')];
    const next = styles.map((style) => style.outerHTML).join("");
    if (next === fingerprint) return;
    fingerprint = next;
    builtins.replaceChildren(...styles.map((style) => style.cloneNode(true)));
  };
  syncStyles();
  const observer = new MutationObserver(syncStyles);
  observer.observe(node.ownerDocument.head, { childList: true, subtree: true, characterData: true, attributes: true });
  let current = $state.raw(initial);
  const overlay = mount(Overlay, {
    target: root,
    props: {
      get snapshot() { return current.snapshot; },
      get pinnedMode() { return current.mode; },
      get artBase() { return current.artBase; },
      preview: true,
    },
  });
  return {
    update(value: PreviewProps) { current = value; },
    destroy() { observer.disconnect(); void unmount(overlay); builtins.remove(); },
  };
}
