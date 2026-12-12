import { useEffect, useRef, useState } from "react";
import { welcomeSteps } from "./welcomeSteps.ts";

/**
 * The welcome screen, shown once on first open in place of the home screen. Three short steps,
 * Next and Skip; finishing or skipping both mean it never shows again.
 */
export function Welcome({ web, onDone, onAdd }: { web: boolean; onDone: () => void; onAdd?: () => void }) {
  const steps = welcomeSteps(web);
  const [at, setAt] = useState(0);
  const heading = useRef<HTMLHeadingElement>(null);
  const last = at === steps.length - 1;

  // Each new step starts at its heading, for keyboards and screen readers. Not on first open:
  // the screen shouldn't open with a focus ring on its title.
  const shown = useRef(at);
  useEffect(() => {
    if (shown.current !== at) heading.current?.focus();
    shown.current = at;
  }, [at]);

  return (
    <section className="welcome panel panel-marked" aria-labelledby="welcome-title" aria-roledescription="welcome">
      <p className="welcome-step quiet">
        Step {at + 1} of {steps.length}
      </p>
      <h2 id="welcome-title" ref={heading} tabIndex={-1}>
        {steps[at].title}
      </h2>
      <p className="welcome-text">{steps[at].text}</p>
      <ol className="welcome-dots" aria-hidden="true">
        {steps.map((s, i) => (
          <li key={s.title} data-on={i === at || undefined} />
        ))}
      </ol>
      <div className="notice-actions">
        {last ? (
          web && onAdd ? (
            <>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => {
                  onDone();
                  onAdd();
                }}
              >
                Add a device
              </button>
              <button type="button" className="btn btn-secondary" onClick={onDone}>
                Get started
              </button>
            </>
          ) : (
            <button type="button" className="btn btn-primary" onClick={onDone}>
              Get started
            </button>
          )
        ) : (
          <>
            <button type="button" className="btn btn-primary" onClick={() => setAt(at + 1)}>
              Next
            </button>
            <button type="button" className="btn btn-ghost" onClick={onDone}>
              Skip
            </button>
          </>
        )}
        {at > 0 && (
          <button type="button" className="btn btn-ghost" onClick={() => setAt(at - 1)}>
            Back
          </button>
        )}
      </div>
    </section>
  );
}
