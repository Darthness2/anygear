/** A device row shown on the home page: real output from `anygear list` on the owner's desk. */
export interface ShownDevice {
  vendorId: number;
  productId: number;
  name: string;
  maker: string;
}

export const FOUND_ON_ONE_DESK: ShownDevice[] = [
  { vendorId: 0x046d, productId: 0xc24f, name: "G29 Driving Force Racing Wheel", maker: "Logitech" },
  { vendorId: 0x046d, productId: 0xc547, name: "USB Receiver (G Pro X Superlight)", maker: "Logitech" },
  { vendorId: 0x373b, productId: 0x1220, name: "RS7 Air", maker: "ATK" },
  { vendorId: 0x054c, productId: 0x0df2, name: "DualSense Edge Wireless Controller", maker: "Sony" },
  { vendorId: 0x0b05, productId: 0x19af, name: "AURA LED Controller", maker: "ASUS" },
  { vendorId: 0x3302, productId: 0x3366, name: "KM-HIFI-384KHZ", maker: "TTGK" },
];

/** The same `vvvv:pppp` form the command-line tool prints. */
export function formatId(vendorId: number, productId: number): string {
  const hex = (n: number) => n.toString(16).padStart(4, "0");
  return `${hex(vendorId)}:${hex(productId)}`;
}

/** How many different makers a list of devices comes from. */
export function makerCount(devices: ShownDevice[]): number {
  return new Set(devices.map((d) => d.maker)).size;
}
