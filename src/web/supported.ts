/**
 * The devices AnyGear can change, one per file in `definitions/` (tests/supported.test.ts keeps the
 * two in step). "Tested" means it has worked on a real one; untested ones were added from public
 * facts and read their limits from the device itself.
 */
export interface SupportedDevice {
  id: string;
  name: string;
  kind: "mouse" | "keyboard" | "wheel" | "headset";
  tested: boolean;
}

export const SUPPORTED: SupportedDevice[] = [
  { id: "logitech-g-pro-x-superlight", name: "Logitech G Pro X Superlight", kind: "mouse", tested: true },
  { id: "logitech-g-pro", name: "Logitech G Pro", kind: "mouse", tested: false },
  { id: "logitech-g-pro-wireless", name: "Logitech G Pro Wireless", kind: "mouse", tested: false },
  { id: "logitech-g-pro-x-superlight-2", name: "Logitech G Pro X Superlight 2", kind: "mouse", tested: false },
  { id: "logitech-g-pro-2", name: "Logitech G Pro 2 Lightspeed", kind: "mouse", tested: false },
  { id: "logitech-pro-x2-superstrike", name: "Logitech PRO X2 Superstrike", kind: "mouse", tested: false },
  { id: "logitech-g203", name: "Logitech G102 / G203", kind: "mouse", tested: false },
  { id: "logitech-g302", name: "Logitech G302 Daedalus Prime", kind: "mouse", tested: false },
  { id: "logitech-g303", name: "Logitech G303 Daedalus Apex", kind: "mouse", tested: false },
  { id: "logitech-g303-shroud", name: "Logitech G303 Shroud Edition", kind: "mouse", tested: false },
  { id: "logitech-g305", name: "Logitech G305", kind: "mouse", tested: false },
  { id: "logitech-g402", name: "Logitech G402 Hyperion Fury", kind: "mouse", tested: false },
  { id: "logitech-g403-hero", name: "Logitech G403 HERO", kind: "mouse", tested: false },
  { id: "logitech-g403", name: "Logitech G403 Prodigy", kind: "mouse", tested: false },
  { id: "logitech-g403-wireless", name: "Logitech G403 Wireless", kind: "mouse", tested: false },
  { id: "logitech-g502-hero", name: "Logitech G502 HERO", kind: "mouse", tested: false },
  { id: "logitech-g502-lightspeed", name: "Logitech G502 Lightspeed", kind: "mouse", tested: false },
  { id: "logitech-g502-proteus-core", name: "Logitech G502 Proteus Core", kind: "mouse", tested: false },
  { id: "logitech-g502-proteus-spectrum", name: "Logitech G502 Proteus Spectrum", kind: "mouse", tested: false },
  { id: "logitech-g502-x", name: "Logitech G502 X", kind: "mouse", tested: false },
  { id: "logitech-g502-x-lightspeed", name: "Logitech G502 X Lightspeed", kind: "mouse", tested: false },
  { id: "logitech-g502-x-plus", name: "Logitech G502 X Plus", kind: "mouse", tested: false },
  { id: "logitech-g602", name: "Logitech G602", kind: "mouse", tested: false },
  { id: "logitech-g603", name: "Logitech G603", kind: "mouse", tested: false },
  { id: "logitech-g604", name: "Logitech G604", kind: "mouse", tested: false },
  { id: "logitech-g703", name: "Logitech G703", kind: "mouse", tested: false },
  { id: "logitech-g703-hero", name: "Logitech G703 HERO", kind: "mouse", tested: false },
  { id: "logitech-g705", name: "Logitech G705", kind: "mouse", tested: false },
  { id: "logitech-g900", name: "Logitech G900 Chaos Spectrum", kind: "mouse", tested: false },
  { id: "logitech-g903", name: "Logitech G903", kind: "mouse", tested: false },
  { id: "logitech-g903-hero", name: "Logitech G903 HERO", kind: "mouse", tested: false },
  { id: "logitech-m325", name: "Logitech M325", kind: "mouse", tested: false },
  { id: "logitech-m500s", name: "Logitech M500s", kind: "mouse", tested: false },
  { id: "logitech-m545", name: "Logitech M545", kind: "mouse", tested: false },
  { id: "logitech-m585", name: "Logitech M585 / M590", kind: "mouse", tested: false },
  { id: "logitech-m720", name: "Logitech M720 Triathlon", kind: "mouse", tested: false },
  { id: "logitech-m705", name: "Logitech Marathon M705", kind: "mouse", tested: false },
  { id: "logitech-mx-anywhere-2", name: "Logitech MX Anywhere 2", kind: "mouse", tested: false },
  { id: "logitech-mx-anywhere-2s", name: "Logitech MX Anywhere 2S", kind: "mouse", tested: false },
  { id: "logitech-mx-anywhere-3", name: "Logitech MX Anywhere 3", kind: "mouse", tested: false },
  { id: "logitech-mx-ergo", name: "Logitech MX Ergo", kind: "mouse", tested: false },
  { id: "logitech-mx-master", name: "Logitech MX Master", kind: "mouse", tested: false },
  { id: "logitech-mx-master-2s", name: "Logitech MX Master 2S", kind: "mouse", tested: false },
  { id: "logitech-mx-master-3", name: "Logitech MX Master 3", kind: "mouse", tested: false },
  { id: "logitech-mx-master-3s", name: "Logitech MX Master 3S", kind: "mouse", tested: false },
  { id: "logitech-mx-master-3s-business", name: "Logitech MX Master 3S for Business", kind: "mouse", tested: false },
  { id: "logitech-mx-master-4", name: "Logitech MX Master 4", kind: "mouse", tested: false },
  { id: "logitech-mx-anywhere-3s", name: "Logitech MX Anywhere 3S", kind: "mouse", tested: false },
  { id: "logitech-mx-anywhere-3b", name: "Logitech MX Anywhere 3 for Business", kind: "mouse", tested: false },
  { id: "logitech-mx-vertical", name: "Logitech MX Vertical", kind: "mouse", tested: false },
  { id: "logitech-mx518", name: "Logitech MX518", kind: "mouse", tested: false },
  { id: "atk-rs7-air", name: "ATK RS7 Air", kind: "keyboard", tested: true },
  { id: "aula-f75", name: "Aula F75", kind: "keyboard", tested: false },
  { id: "aula-hero-68", name: "Aula HERO 68 HE", kind: "keyboard", tested: false },
  { id: "aula-mini60he-max", name: "Aula MINI60HE MAX", kind: "keyboard", tested: false },
  { id: "corsair-ironclaw-rgb-wireless", name: "Corsair Ironclaw RGB Wireless", kind: "mouse", tested: false },
  { id: "corsair-vanguard-96", name: "Corsair Vanguard 96", kind: "keyboard", tested: false },
  { id: "gamakay-lk67", name: "GamaKay LK67", kind: "keyboard", tested: false },
  { id: "glorious-model-o", name: "Glorious Model O / O-", kind: "mouse", tested: false },
  { id: "moza-r3", name: "MOZA R3", kind: "wheel", tested: false },
  { id: "moza-r5", name: "MOZA R5", kind: "wheel", tested: false },
  { id: "moza-r9", name: "MOZA R9", kind: "wheel", tested: false },
  { id: "moza-r12", name: "MOZA R12", kind: "wheel", tested: false },
  { id: "moza-r16-r21", name: "MOZA R16 / R21", kind: "wheel", tested: false },
  { id: "redragon-k708-pro", name: "Redragon K708 Pro", kind: "keyboard", tested: false },
  { id: "steelseries-apex-pro", name: "SteelSeries Apex Pro", kind: "keyboard", tested: false },
  { id: "steelseries-apex-pro-tkl", name: "SteelSeries Apex Pro TKL", kind: "keyboard", tested: false },
  { id: "steelseries-apex-7", name: "SteelSeries Apex 7", kind: "keyboard", tested: false },
  { id: "steelseries-apex-7-tkl", name: "SteelSeries Apex 7 TKL", kind: "keyboard", tested: false },
  { id: "steelseries-apex-5", name: "SteelSeries Apex 5", kind: "keyboard", tested: false },
  { id: "steelseries-apex-pro-gen-3", name: "SteelSeries Apex Pro Gen 3", kind: "keyboard", tested: false },
  { id: "wooting-two-he-arm", name: "Wooting Two HE (ARM)", kind: "keyboard", tested: false },
  { id: "wooting-60he-arm", name: "Wooting 60HE (ARM)", kind: "keyboard", tested: false },
  { id: "wooting-60he-plus", name: "Wooting 60HE+", kind: "keyboard", tested: false },
  { id: "wooting-60he-v2", name: "Wooting 60HE v2", kind: "keyboard", tested: false },
  { id: "wooting-80he", name: "Wooting 80HE", kind: "keyboard", tested: false },
  { id: "wooting-80he-plus", name: "Wooting 80HE+", kind: "keyboard", tested: false },
  { id: "wooting-uwu", name: "Wooting UwU", kind: "keyboard", tested: false },
  { id: "wooting-uwu-rgb", name: "Wooting UwU RGB", kind: "keyboard", tested: false },
  { id: "logitech-g29", name: "Logitech G29 Driving Force", kind: "wheel", tested: true },
  { id: "logitech-g920", name: "Logitech G920 Driving Force", kind: "wheel", tested: false },
  { id: "logitech-g923", name: "Logitech G923 (PlayStation and PC)", kind: "wheel", tested: false },
  { id: "logitech-g923-xbox", name: "Logitech G923 (Xbox and PC)", kind: "wheel", tested: false },
  { id: "logitech-g213", name: "Logitech G213 Prodigy", kind: "keyboard", tested: false },
  { id: "logitech-g512", name: "Logitech G512", kind: "keyboard", tested: false },
  { id: "logitech-g815", name: "Logitech G815", kind: "keyboard", tested: false },
  { id: "logitech-g915-tkl", name: "Logitech G915 TKL", kind: "keyboard", tested: false },
  { id: "logitech-g533", name: "Logitech G533", kind: "headset", tested: false },
  { id: "logitech-g535", name: "Logitech G535", kind: "headset", tested: false },
  { id: "logitech-g733", name: "Logitech G733", kind: "headset", tested: false },
  { id: "logitech-g935", name: "Logitech G935", kind: "headset", tested: false },
  { id: "logitech-pro-x-wireless-headset", name: "Logitech PRO X Wireless Headset", kind: "headset", tested: false },
  { id: "razer-blackshark-v2-pro", name: "Razer BlackShark V2 Pro (2023)", kind: "headset", tested: false },
  { id: "steelseries-arctis-1", name: "SteelSeries Arctis 1 Wireless, 7P and 7X", kind: "headset", tested: false },
  { id: "steelseries-arctis-7", name: "SteelSeries Arctis 7 and Arctis Pro", kind: "headset", tested: false },
  { id: "steelseries-arctis-7-plus", name: "SteelSeries Arctis 7+", kind: "headset", tested: false },
  { id: "steelseries-arctis-nova-3", name: "SteelSeries Arctis Nova 3", kind: "headset", tested: false },
  { id: "steelseries-arctis-nova-5", name: "SteelSeries Arctis Nova 5", kind: "headset", tested: false },
  { id: "steelseries-arctis-nova-7", name: "SteelSeries Arctis Nova 7", kind: "headset", tested: false },
  { id: "steelseries-arctis-nova-pro-wireless", name: "SteelSeries Arctis Nova Pro Wireless", kind: "headset", tested: false },
  { id: "hyperx-cloud-alpha-wireless", name: "HyperX Cloud Alpha Wireless", kind: "headset", tested: false },
  { id: "hyperx-cloud-flight", name: "HyperX Cloud Flight", kind: "headset", tested: false },
  { id: "hyperx-cloud-3", name: "HyperX Cloud III", kind: "headset", tested: false },
  { id: "audeze-maxwell", name: "Audeze Maxwell", kind: "headset", tested: false },
  { id: "logitech-driving-force-gt", name: "Logitech Driving Force GT", kind: "wheel", tested: false },
  { id: "logitech-g25", name: "Logitech G25", kind: "wheel", tested: false },
  { id: "logitech-g27", name: "Logitech G27", kind: "wheel", tested: false },
];

/**
 * How many keyboards running QMK with VIA or Vial AnyGear knows (definitions/via/keyboards.tsv, from
 * VIA's and Vial's own lists): their keymaps can be changed on every layer. A test keeps this in step.
 */
export const VIA_KEYBOARDS = 2144;

/**
 * How many Razer mice AnyGear knows (definitions/razer/mice.tsv, from OpenRazer's data): their
 * DPI, polling rate and battery. A test keeps this in step.
 */
export const RAZER_MICE = 117;

/**
 * How many Razer keyboards and keypads AnyGear knows (definitions/razer/keyboards.tsv, from
 * OpenRazer's data): their backlight. A test keeps this in step.
 */
export const RAZER_KEYBOARDS = 48;

/**
 * How many SteelSeries mice AnyGear knows (definitions/steelseries/mice.tsv, from rivalcfg's data):
 * their DPI steps, polling rate and battery. A test keeps this in step.
 */
export const STEELSERIES_MICE = 76;

/** Every device AnyGear has a definition for: its own files, Razer's and SteelSeries' lists, and VIA keyboards. */
export const TOTAL_DEVICES = SUPPORTED.length + RAZER_MICE + RAZER_KEYBOARDS + STEELSERIES_MICE + VIA_KEYBOARDS;

/** Devices verified on real hardware. VIA, Razer and SteelSeries devices have none yet (all are untested). */
export const VERIFIED_DEVICES = SUPPORTED.filter((d) => d.tested).length;

/** The rest, which were added from public facts and need someone to test them. */
export const NEED_TESTERS = TOTAL_DEVICES - VERIFIED_DEVICES;

/** "about 2,500": a count rounded to the hundred, for sentences where the exact number would date. */
export const about = (n: number) => `about ${(Math.round(n / 100) * 100).toLocaleString("en")}`;

/** The honest one-line claim: "3 verified on real hardware, about 2,500 need testers". */
export const CLAIM = `${VERIFIED_DEVICES} verified on real hardware, ${about(NEED_TESTERS)} need testers`;

export const KIND_NAMES: Record<SupportedDevice["kind"], string> = {
  mouse: "Mice",
  keyboard: "Keyboards",
  wheel: "Racing wheels",
  headset: "Headsets",
};
