import { test } from "node:test";
import assert from "node:assert/strict";
import { splitAudioName } from "../src/app/types.ts";

test("Windows endpoint names split into the chosen name and the hardware", () => {
  assert.deepEqual(splitAudioName("IEMs (3- KM-HIFI-384KHZ)"), { label: "IEMs", hardware: "KM-HIFI-384KHZ" });
  assert.deepEqual(splitAudioName("Microphone (EMEET SmartCam C960)"), { label: "EMEET SmartCam C960", hardware: "Microphone" });
  assert.deepEqual(splitAudioName("Speakers (Realtek(R) Audio)"), { label: "Realtek(R) Audio", hardware: "Speakers" });
  assert.deepEqual(splitAudioName("Realtek Digital Output (Realtek(R) Audio)"), { label: "Realtek Digital Output", hardware: "Realtek(R) Audio" });
});

test("names without brackets (Linux, macOS) are left alone", () => {
  assert.deepEqual(splitAudioName("Built-in Audio Analog Stereo"), { label: "Built-in Audio Analog Stereo", hardware: null });
});
