/**
 * Turning what the browser says about a HID device (WebHID) into the shapes AnyGear's device code
 * uses on a computer. Pure, so it is tested without a browser (tests/webhid.test.ts).
 */

/** The parts of WebHID's HIDReportItem that AnyGear reads. */
export interface ReportItem {
  isConstant?: boolean;
  isRange?: boolean;
  usages?: number[];
  usageMinimum?: number;
  usageMaximum?: number;
  reportSize?: number;
  reportCount?: number;
  logicalMinimum?: number;
  logicalMaximum?: number;
}

export interface ReportInfo {
  reportId?: number;
  items?: ReportItem[];
}

export interface CollectionInfo {
  usagePage?: number;
  usage?: number;
  children?: CollectionInfo[];
  inputReports?: ReportInfo[];
}

export interface HidDeviceInfo {
  vendorId: number;
  productId: number;
  productName: string;
  collections: readonly CollectionInfo[];
}

/** One interface, as `anygear_core::InterfaceInfo`. */
export interface InterfaceInfo {
  vendor_id: number;
  product_id: number;
  manufacturer: string | null;
  product: string | null;
  usage_page: number;
  usage: number;
  interface_number: number;
  path: string;
}

/** One input field, as `anygear_core::joystick::Field`. */
export interface Field {
  report_id: number;
  page: number;
  usage: number;
  bit: number;
  size: number;
  min: number;
  max: number;
}

/** Each top-level collection is one interface, as the operating system lists them. The path is
 *  `<device id>/<collection index>`. The browser doesn't give the maker's name, and serial
 *  numbers are never read. */
export function interfacesOf(device: HidDeviceInfo, id: string): InterfaceInfo[] {
  return device.collections.map((c, i) => ({
    vendor_id: device.vendorId,
    product_id: device.productId,
    manufacturer: null,
    product: device.productName || null,
    usage_page: c.usagePage ?? 0,
    usage: c.usage ?? 0,
    interface_number: -1,
    path: `${id}/${i}`,
  }));
}

/** Splits a path from [`interfacesOf`] into the device id and collection index. */
export function parsePath(path: string): { id: string; collection: number } | null {
  const at = path.lastIndexOf("/");
  const collection = Number(path.slice(at + 1));
  if (at <= 0 || !Number.isInteger(collection) || collection < 0) return null;
  return { id: path.slice(0, at), collection };
}

/** A collection and everything inside it, parent first. */
function walk(c: CollectionInfo): CollectionInfo[] {
  return [c, ...(c.children ?? []).flatMap(walk)];
}

/** The input report IDs a collection receives. */
export function inputReportIds(c: CollectionInfo): Set<number> {
  return new Set(walk(c).flatMap((x) => (x.inputReports ?? []).map((r) => r.reportId ?? 0)));
}

/**
 * The input fields of a collection, with bit positions counted per report ID from the start of
 * the report's data (after its ID), as `joystick::parse_descriptor` finds them in the raw
 * descriptor. Padding is skipped but still takes its bits. Browsers list each item under the
 * collection it sits in; nested collections are counted after their parent's own items, which is
 * where game controllers put them.
 */
export function inputFields(c: CollectionInfo): Field[] {
  const fields: Field[] = [];
  const bits = new Map<number, number>();
  for (const collection of walk(c)) {
    for (const report of collection.inputReports ?? []) {
      const id = report.reportId ?? 0;
      let bit = bits.get(id) ?? 0;
      for (const item of report.items ?? []) {
        const size = item.reportSize ?? 0;
        const count = item.reportCount ?? 0;
        if (!item.isConstant) {
          const usages = item.usages ?? [];
          for (let n = 0; n < count; n++) {
            let usage = 0;
            if (item.isRange && item.usageMinimum !== undefined) {
              usage = Math.min(item.usageMinimum + n, item.usageMaximum ?? item.usageMinimum);
            } else if (usages.length) {
              usage = usages[Math.min(n, usages.length - 1)];
            }
            fields.push({
              report_id: id,
              page: (usage >>> 16) & 0xffff,
              usage: usage & 0xffff,
              bit: bit + n * size,
              size,
              min: item.logicalMinimum ?? 0,
              max: item.logicalMaximum ?? 0,
            });
          }
        }
        bit += size * count;
      }
      bits.set(id, bit);
    }
  }
  return fields;
}

/** An input report as the device code reads it on a computer: numbered reports start with their
 *  ID, unnumbered ones are the data alone. */
export function reportBytes(reportId: number, data: Uint8Array): Uint8Array {
  if (reportId === 0) return data;
  const out = new Uint8Array(data.length + 1);
  out[0] = reportId;
  out.set(data, 1);
  return out;
}
