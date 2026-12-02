/**
 * Slides one highlight between the options of every segmented control in the app, instead of
 * each option switching its own background. A single observer covers all of them, so the
 * components stay plain buttons with aria-checked.
 */
export function installSegmentedThumbs(root: HTMLElement): () => void {
  const seen = new WeakSet<HTMLElement>();

  const place = (group: HTMLElement, animate: boolean) => {
    const on = group.querySelector<HTMLElement>(':scope > [aria-checked="true"], :scope > [aria-selected="true"]');
    if (!on) {
      group.removeAttribute("data-thumb");
      return;
    }
    const x = `${on.offsetLeft}px`;
    const w = `${on.offsetWidth}px`;
    const had = group.hasAttribute("data-thumb");
    if (had && group.style.getPropertyValue("--thumb-x") === x && group.style.getPropertyValue("--thumb-w") === w) return;
    // First placement, or the control was resized: jump instead of sliding.
    const still = !animate || !had;
    if (still) group.setAttribute("data-still", "");
    group.style.setProperty("--thumb-x", x);
    group.style.setProperty("--thumb-w", w);
    group.setAttribute("data-thumb", "");
    if (still) {
      void getComputedStyle(group, "::before").transform;
      group.removeAttribute("data-still");
    }
  };

  const resized = new ResizeObserver((entries) => {
    for (const e of entries) place(e.target as HTMLElement, false);
  });

  const scan = () => {
    for (const group of root.querySelectorAll<HTMLElement>(".segmented")) {
      if (seen.has(group)) {
        place(group, true);
      } else {
        seen.add(group);
        resized.observe(group);
        place(group, false);
      }
    }
  };

  const changes = new MutationObserver(scan);
  changes.observe(root, { subtree: true, childList: true, attributes: true, attributeFilter: ["aria-checked", "aria-selected"] });
  scan();
  return () => {
    changes.disconnect();
    resized.disconnect();
  };
}
