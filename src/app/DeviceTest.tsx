import { useCallback, useEffect, useRef, useState } from "react";
import { MAX_LINK, deviceReportLink } from "../web/links.ts";
import { applyProfile, buildReport, inTauri, errorText, reportCheck, reportPlan, saveReport } from "./backend.ts";
import { readResult, reportName, resultLine, summary, title, worked, writeResult, type Check, type CheckResult, type Observed, type Plan, type Report } from "./deviceTest.ts";
import { onWeb } from "./platform.ts";
import { openExternal, reportDevice, reportDeviceResult, whereAmI } from "./report.ts";
import { reportEndpoint, sendReport } from "./sendReport.ts";
import { deviceKey, type Device, type DeviceControls } from "./types.ts";

/** The longest link the desktop app opens through the system. */
const DESKTOP_LINK = 2000;

type Phase =
  | { at: "loading" }
  | { at: "intro" }
  /** A change is being made or put back. */
  | { at: "working"; index: number; doing: "change" | "restore" }
  /** The change is on the device; waiting to hear whether it shows. */
  | { at: "asking"; index: number; matched: boolean }
  /** A setting couldn't be put back: everything stops here. */
  | { at: "stuck"; message: string }
  | { at: "review" }
  | { at: "done"; report: Report; json: string }
  | { at: "failed"; message: string };

/**
 * "Test this device": runs the service's safe checks one at a time, puts every change back, and
 * ends with the report as it would be sent. It sits in the page where the settings were, never in
 * a pop-up, and nothing leaves the computer until one of the last three buttons is pressed.
 */
export function DeviceTest({
  device,
  controls,
  version,
  onControls,
  onClose,
}: {
  device: Device;
  controls: DeviceControls;
  version: string | null;
  /** The device's settings after a change, so the rest of the page stays true. */
  onControls: (c: DeviceControls) => void;
  onClose: () => void;
}) {
  const [phase, setPhase] = useState<Phase>({ at: "loading" });
  const [plan, setPlan] = useState<Plan | null>(null);
  const [results, setResults] = useState<CheckResult[]>([]);
  const [notes, setNotes] = useState("");
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState("");
  /** The report this panel has sent to anygear.app, so it isn't sent twice. */
  const [sent, setSent] = useState<string | null>(null);
  /** The change that is on the device right now, to put back if the panel goes away. */
  const pending = useRef<Check | null>(null);
  const heading = useRef<HTMLHeadingElement>(null);

  // The app lists devices again every few seconds, which hands this panel a new `device` object
  // for the same device. Everything below follows the device itself (its USB ID), never the
  // object, or each refresh would start the plan over and put a change back mid-question.
  const key = deviceKey(device);
  const latest = useRef(device);
  latest.current = device;

  useEffect(() => {
    let gone = false;
    reportPlan(latest.current)
      .then((p) => {
        if (gone) return;
        setPlan(p);
        setPhase({ at: "intro" });
      })
      .catch((e) => !gone && setPhase({ at: "failed", message: errorText(e) }));
    return () => {
      gone = true;
    };
  }, [key]);

  // Closing the panel or leaving the page mid-check still puts the setting back.
  useEffect(
    () => () => {
      const check = pending.current;
      if (check?.restore) void reportCheck(latest.current, check.restore).catch(() => undefined);
    },
    [key],
  );

  // Each step starts at its heading, for keyboards and screen readers.
  const step = phase.at === "working" || phase.at === "asking" ? `${phase.at}${phase.index}` : phase.at;
  useEffect(() => {
    if (step !== "loading" && !step.startsWith("working")) heading.current?.focus();
  }, [step]);

  const restore = useCallback(
    async (check: Check): Promise<string | null> => {
      try {
        const back = await reportCheck(device, check.restore!);
        onControls(back.controls);
        if (!back.matched) return "AnyGear couldn’t put this setting back as it was, so the checks stopped here.";
        pending.current = null;
        return null;
      } catch (e) {
        const why = errorText(e).replace(/\.$/, "");
        return `AnyGear couldn’t put ${title(check.capability).toLowerCase()} back as it was (${why.charAt(0).toLowerCase()}${why.slice(1)}), so the checks stopped here.`;
      }
    },
    [device, onControls],
  );

  /** Runs checks from `from` until one needs an answer or all are done. */
  const run = useCallback(
    async (from: number, sofar: CheckResult[]) => {
      if (!plan) return;
      const done = [...sofar];
      for (let i = from; i < plan.checks.length; i++) {
        const check = plan.checks[i];
        if (check.kind === "read" || !check.change || !check.restore) {
          done.push(readResult(check));
          continue;
        }
        setResults([...done]);
        setPhase({ at: "working", index: i, doing: "change" });
        pending.current = check;
        let matched = false;
        try {
          const made = await reportCheck(device, check.change);
          onControls(made.controls);
          matched = made.matched;
        } catch {
          // Refused or failed: put back whatever did change, and note that it wasn't kept.
        }
        if (matched) {
          setPhase({ at: "asking", index: i, matched });
          return;
        }
        const failed = await restore(check);
        if (failed) return setPhase({ at: "stuck", message: failed });
        done.push(writeResult(check, false, "not_checked"));
      }
      setResults(done);
      setPhase({ at: "review" });
    },
    [plan, device, onControls, restore],
  );

  const answer = async (index: number, observed: Observed) => {
    if (!plan) return;
    const check = plan.checks[index];
    setPhase({ at: "working", index, doing: "restore" });
    const failed = await restore(check);
    if (failed) return setPhase({ at: "stuck", message: failed });
    await run(index + 1, [...results, writeResult(check, true, observed)]);
  };

  const make = async () => {
    setBusy(true);
    try {
      const report = await buildReport(device, results, notes.trim());
      setSaid("");
      setSent(null);
      setPhase({ at: "done", report, json: JSON.stringify(report, null, 2) });
    } catch (e) {
      setSaid(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const applyOriginal = async () => {
    setBusy(true);
    try {
      const done = await applyProfile(device, "Original");
      onControls(done.controls);
      pending.current = null;
      onClose();
    } catch (e) {
      setSaid(errorText(e));
    } finally {
      setBusy(false);
    }
  };

  const copy = async (json: string): Promise<boolean> => {
    try {
      await navigator.clipboard.writeText(json);
      return true;
    } catch {
      return false;
    }
  };

  /** Straight to AnyGear, no account: the JSON on screen is exactly what goes. */
  const submit = async (json: string) => {
    setBusy(true);
    setSaid("Sending…");
    const result = await sendReport(json, reportEndpoint(onWeb));
    setBusy(false);
    if (result.ok) {
      setSent(json);
      setSaid(`Sent as report ${result.id}. Thank you! The maintainer reads every report; once it’s added, this device’s status on anygear.app/devices changes.`);
    } else {
      setSaid(`${result.message} Your report is still here, so you can try again, send it on GitHub or save it.`);
    }
  };

  const sendOnGitHub = async (report: Report, json: string) => {
    if (!plan) return;
    const ctx = { version, device: reportDevice(device, controls), where: whereAmI() };
    // The desktop app hands the link to the system, and Windows may cut one past about 2,000 characters.
    const link = deviceReportLink(ctx, { result: report.result, summary: summary(plan.checks, results), json }, inTauri ? DESKTOP_LINK : MAX_LINK);
    if (link.fits) {
      setSaid("GitHub is open with the report filled in. It’s sent only when you press Submit there.");
    } else {
      // Too long for a link: the form opens without it and the report waits on the clipboard.
      const copied = await copy(json);
      setSaid(
        copied
          ? "The report is too long to put in the link, so it’s been copied. Paste it into the “Device report” box on the GitHub page."
          : "The report is too long to put in the link. Copy it here, then paste it into the “Device report” box on the GitHub page.",
      );
    }
    openExternal(link.url);
  };

  const total = plan?.checks.length ?? 0;
  const writes = plan?.checks.filter((c) => c.kind === "write").length ?? 0;
  const name = controls.name;

  return (
    <section className="card device-test" data-wide aria-labelledby="device-test-title">
      <div className="card-head">
        <h3 id="device-test-title" ref={heading} tabIndex={-1}>
          {phase.at === "done" ? "Your report" : phase.at === "review" ? "All checks done" : `Test this ${controls.kind === "other" ? "device" : controls.kind}`}
        </h3>
        {(phase.at === "working" || phase.at === "asking") && (
          <span className="quiet">
            Check {phase.index + 1} of {total}
          </span>
        )}
      </div>

      {phase.at === "loading" && <p className="card-note" aria-busy="true">Seeing what can be checked…</p>}

      {phase.at === "failed" && (
        <>
          <p className="card-note" role="alert">{phase.message}</p>
          <div className="notice-actions">
            <button type="button" className="btn btn-secondary" onClick={onClose}>
              Close
            </button>
          </div>
        </>
      )}

      {phase.at === "intro" && total === 0 && (
        <>
          <p className="card-note">
            There’s nothing AnyGear can check on the {name} by itself right now. You can still tell us how it went in your own words.
          </p>
          <div className="notice-actions">
            <button type="button" className="btn btn-primary" onClick={() => reportDeviceResult({ version, device: reportDevice(device, controls) })}>
              Write a report on GitHub
            </button>
            <button type="button" className="btn btn-ghost" onClick={onClose}>
              Close
            </button>
          </div>
        </>
      )}

      {phase.at === "intro" && total > 0 && plan && (
        <>
          <p className="card-note">
            AnyGear will run {total === 1 ? "one check" : `${total} checks`} on the {name}
            {writes > 0
              ? `: it reads a few settings, and changes ${writes === 1 ? "one" : writes} for a moment so you can say whether you saw it. Each change is put back before the next.`
              : total === 1
                ? ", which only reads a setting."
                : ", all of them only reading settings."}{" "}
            At the end you see the report, and nothing is sent unless you choose to send it.
          </p>
          <ul className="test-list">
            {plan.checks.map((c, i) => (
              <li key={i}>
                <span className="test-kind">{c.kind === "read" ? "Read" : "Change"}</span>
                {c.kind === "read" ? c.question : `${title(c.capability)}: ${String(c.original)} → ${String(c.requested)}, then back`}
              </li>
            ))}
          </ul>
          <div className="notice-actions">
            <button type="button" className="btn btn-primary" onClick={() => void run(0, [])}>
              Start
            </button>
            <button type="button" className="btn btn-ghost" onClick={onClose}>
              Not now
            </button>
          </div>
        </>
      )}

      {phase.at === "working" && plan && (
        <p className="card-note" role="status">
          {phase.doing === "change" ? `Changing ${title(plan.checks[phase.index].capability).toLowerCase()}…` : "Putting it back…"}
        </p>
      )}

      {phase.at === "asking" && plan && (
        <>
          <p className="test-question">{plan.checks[phase.index].question}</p>
          <p className="card-note">Whatever you answer, it’s put back.</p>
          <div className="notice-actions" role="group" aria-label="What did you see?">
            <button type="button" className="btn btn-primary" onClick={() => void answer(phase.index, "yes")}>
              Yes
            </button>
            <button type="button" className="btn btn-secondary" onClick={() => void answer(phase.index, "no")}>
              No
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => void answer(phase.index, "not_checked")}>
              Can’t tell
            </button>
          </div>
        </>
      )}

      {phase.at === "stuck" && (
        <>
          <p className="card-note" role="alert">
            {phase.message} Applying the Original profile puts the {name} back to how it was before AnyGear first changed it.
          </p>
          <div className="notice-actions">
            <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void applyOriginal()}>
              Apply Original
            </button>
            <button type="button" className="btn btn-ghost" disabled={busy} onClick={onClose}>
              Close
            </button>
          </div>
        </>
      )}

      {phase.at === "review" && plan && (
        <>
          <p className="card-note">Every setting is back as it was. This is what the report will say:</p>
          <ul className="test-list">
            {results.map((r, i) => (
              <li key={i} data-ok={worked(r)}>
                <span className="status-dot" data-state={worked(r) ? "ok" : "warn"} aria-hidden="true" />
                {resultLine(plan.checks[i], r)}
              </li>
            ))}
          </ul>
          <label className="test-notes">
            <span>Anything to add? (optional)</span>
            <textarea
              className="input"
              rows={3}
              maxLength={1000}
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="What you noticed, the firmware version if you know it. No serial numbers or names."
            />
          </label>
          <div className="notice-actions">
            <button type="button" className="btn btn-primary" disabled={busy} onClick={() => void make()}>
              Make the report
            </button>
            <button type="button" className="btn btn-ghost" disabled={busy} onClick={onClose}>
              Discard
            </button>
          </div>
        </>
      )}

      {phase.at === "done" && plan && (
        <>
          <p className="card-note">
            {sent === phase.json
              ? "This is the report you sent."
              : "This is the whole report, exactly as it would be sent. Nothing has been sent yet."}
          </p>
          <pre className="test-report" tabIndex={0} aria-label="The report">
            {phase.json}
          </pre>
          <div className="notice-actions">
            <button type="button" className="btn btn-primary" disabled={busy || sent === phase.json} onClick={() => void submit(phase.json)}>
              {sent === phase.json ? "Sent" : "Send report"}
            </button>
            <button type="button" className="btn btn-secondary" onClick={() => void sendOnGitHub(phase.report, phase.json)}>
              Send on GitHub
            </button>
            <button
              type="button"
              className="btn btn-secondary"
              onClick={() => void copy(phase.json).then((ok) => setSaid(ok ? "Copied." : "Couldn’t copy. Select the report and copy it by hand."))}
            >
              Copy
            </button>
            <button
              type="button"
              className="btn btn-secondary"
              onClick={() =>
                void saveReport(phase.json, reportName(plan, phase.report))
                  .then((saved) => saved && setSaid("Saved."))
                  .catch((e) => setSaid(errorText(e)))
              }
            >
              Save as a file
            </button>
            <button type="button" className="btn btn-ghost" onClick={() => setPhase({ at: "review" })}>
              Change the note
            </button>
            <button type="button" className="btn btn-ghost" onClick={onClose}>
              Close
            </button>
          </div>
          <p className="card-hint">
            Send report needs no account: it goes privately to AnyGear’s maintainer at anygear.app. Send on GitHub posts it publicly
            from your GitHub account instead. The report holds no serial number and nothing you typed apart from your note.
          </p>
        </>
      )}

      <p className="card-note test-said" role="status" aria-live="polite">
        {said}
      </p>
    </section>
  );
}
