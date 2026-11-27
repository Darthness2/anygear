/** Small page behaviours shared by every website page: header shadow on scroll, and a single
 *  fade-up for sections as they first scroll into view. */
export function startMotion(): void {
  const header = document.querySelector<HTMLElement>(".site-header");
  const onScroll = () => header?.toggleAttribute("data-scrolled", window.scrollY > 8);
  window.addEventListener("scroll", onScroll, { passive: true });
  onScroll();

  if (!("IntersectionObserver" in window)) return;
  const observer = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (entry.isIntersecting) {
          entry.target.setAttribute("data-shown", "");
          observer.unobserve(entry.target);
        }
      }
    },
    { rootMargin: "0px 0px -10% 0px" },
  );
  for (const el of document.querySelectorAll(".reveal")) observer.observe(el);
}
