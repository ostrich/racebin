type Options = {
  trigger: () => HTMLButtonElement;
  focus: string;
  align?: "start" | "end";
  margin?: number;
  verticalAnchor?: () => Element;
};

// Native popovers own dismissal, expanded state and focus restoration.
// A queued toggle event can arrive after the first paint, so only reveal
// the popup once we have measured it in the top layer.
export function anchoredPopover(popup: HTMLElement, options: Options) {
  const margin = options.margin ?? 16;
  const gap = 6;
  function position() {
    const trigger = options.trigger().getBoundingClientRect();
    const anchor = options.verticalAnchor?.().getBoundingClientRect() ?? trigger;
    const { width, height } = popup.getBoundingClientRect();
    const left = options.align === "end" ? trigger.right - width : trigger.left;
    const below = anchor.bottom + gap;
    const above = anchor.top - height - gap;
    const bottomLimit = innerHeight - height - margin;
    const top = below > bottomLimit && above >= margin ? above : below;
    popup.style.left = Math.max(margin, Math.min(left, innerWidth - width - margin)) + "px";
    popup.style.top = Math.max(margin, Math.min(top, bottomLimit)) + "px";
  }

  function stop() {
    popup.style.removeProperty("visibility");
    window.removeEventListener("resize", position);
    window.removeEventListener("scroll", position, true);
    observer.disconnect();
  }
  const observer = new ResizeObserver(position);
  function toggle() {
    if (!popup.matches(":popover-open")) return;
    position();
    popup.style.visibility = "visible";
    window.addEventListener("resize", position);
    window.addEventListener("scroll", position, true);
    observer.observe(popup);
    popup.querySelector<HTMLElement>(options.focus)?.focus({ preventScroll: true });
  }
  popup.addEventListener("beforetoggle", stop);
  popup.addEventListener("toggle", toggle);
  return {
    destroy() {
      stop();
      popup.removeEventListener("beforetoggle", stop);
      popup.removeEventListener("toggle", toggle);
    }
  };
}
