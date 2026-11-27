import type { Device } from "./types.ts";

/** Real readings from the owner's desk, for checking the UI in a browser without Tauri. */
const i = (interface_number: number, usage_page: number, usage: number) => ({
  interface_number,
  usage_page,
  usage,
  path: `mock-${interface_number}-${usage_page}-${usage}`,
});

export const MOCK_DEVICES: Device[] = [
  { vendor_id: 0x046d, product_id: 0xc24f, manufacturer: "Logitech", product: "G29 Driving Force Racing Wheel", interfaces: [i(0, 0x01, 0x04), i(1, 0xff00, 0x01), i(1, 0xff00, 0x02)] },
  { vendor_id: 0x046d, product_id: 0xc547, manufacturer: "Logitech", product: "USB Receiver", interfaces: [i(0, 0x01, 0x02), i(1, 0x01, 0x06), i(1, 0x01, 0x80), i(1, 0x0c, 0x01), i(2, 0xff00, 0x01), i(2, 0xff00, 0x02)] },
  { vendor_id: 0x054c, product_id: 0x0df2, manufacturer: "Sony Interactive Entertainment", product: "DualSense Edge Wireless Controller", interfaces: [i(3, 0x01, 0x05)] },
  { vendor_id: 0x0b05, product_id: 0x19af, manufacturer: "AsusTek Computer Inc.", product: "AURA LED Controller", interfaces: [i(2, 0xff72, 0xa1)] },
  { vendor_id: 0x3302, product_id: 0x3366, manufacturer: "TTGK Technology Co.,Ltd", product: "KM-HIFI-384KHZ", interfaces: [i(3, 0x0c, 0x01), i(3, 0x0c, 0x01)] },
  { vendor_id: 0x373b, product_id: 0x1220, manufacturer: "ATK", product: "RS7 Air", interfaces: [i(0, 0x01, 0x02), i(0, 0x01, 0x06), i(0, 0x01, 0x06), i(0, 0x01, 0x80), i(0, 0x0c, 0x01), i(1, 0xff60, 0x61)] },
];
