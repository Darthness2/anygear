/** What the welcome screen says, apart from the screen so it can be tested. */

import { NEED_TESTERS, VERIFIED_DEVICES, about } from "../web/supported.ts";

/** One step of the welcome screen. */
export interface WelcomeStep {
  title: string;
  text: string;
}

/** What the welcome screen says, in the desktop app or on the website. Pure, so it is tested. */
export function welcomeSteps(web: boolean): WelcomeStep[] {
  return [
    {
      title: "One app for all your gear",
      text: "AnyGear sets up mice, keyboards and racing wheels from any maker, in one place. It’s free and open source, and nothing you type or your devices’ serial numbers ever leave this computer.",
    },
    web
      ? {
          title: "Add your device",
          text: "Your browser asks which device AnyGear may use, and lists only the ones it supports. Nothing is installed, and your settings stay in this browser.",
        }
      : {
          title: "Plug in your devices",
          text: "AnyGear finds them by itself and lists them all. Pick one to see its settings; devices it can’t change yet are listed too, so you can see what’s connected.",
        },
    {
      title: "Untested? You can help",
      text: `${VERIFIED_DEVICES} devices are verified on real hardware so far; ${about(NEED_TESTERS)} more were added from public facts and need testers. Click a device’s Untested badge to run Test this device: a few safe checks, each one put back, then a report you choose whether to send. No account needed.`,
    },
  ];
}
