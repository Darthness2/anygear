import { test } from "node:test";
import assert from "node:assert/strict";
import { inputFields, inputReportIds, interfacesOf, parsePath, reportBytes, type CollectionInfo } from "../src/web/app/hid.ts";

const usage = (page: number, id: number) => (page << 16) | id;

/** The G29's joystick collection as Chrome describes it (the same descriptor the service reads). */
const g29: CollectionInfo = {
  usagePage: 0x01,
  usage: 0x04,
  inputReports: [
    {
      reportId: 0,
      items: [
        { usages: [usage(1, 0x39)], reportSize: 4, reportCount: 1, logicalMinimum: 0, logicalMaximum: 7 },
        { isRange: true, usageMinimum: usage(9, 1), usageMaximum: usage(9, 0x19), reportSize: 1, reportCount: 25, logicalMinimum: 0, logicalMaximum: 1 },
        { isConstant: true, reportSize: 3, reportCount: 1 },
        { usages: [usage(1, 0x30)], reportSize: 16, reportCount: 1, logicalMinimum: 0, logicalMaximum: 65535 },
        { usages: [usage(1, 0x32), usage(1, 0x35), usage(1, 0x31)], reportSize: 8, reportCount: 3, logicalMinimum: 0, logicalMaximum: 255 },
        { usages: [usage(0xff00, 1)], reportSize: 8, reportCount: 2, logicalMinimum: 0, logicalMaximum: 255 },
      ],
    },
  ],
};

test("input fields land on the same bits as the service finds in the raw descriptor", () => {
  const fields = inputFields(g29);
  const at = (page: number, id: number) => fields.find((f) => f.page === page && f.usage === id);
  assert.deepEqual(at(1, 0x39), { report_id: 0, page: 1, usage: 0x39, bit: 0, size: 4, min: 0, max: 7 });
  assert.equal(at(9, 1)?.bit, 4);
  assert.equal(at(9, 25)?.bit, 28);
  assert.equal(fields.filter((f) => f.page === 9).length, 25);
  // Padding is skipped but takes its 3 bits.
  assert.equal(at(1, 0x30)?.bit, 32);
  assert.equal(at(1, 0x30)?.max, 65535);
  assert.equal(at(1, 0x32)?.bit, 48);
  assert.equal(at(1, 0x35)?.bit, 56);
  assert.equal(at(1, 0x31)?.bit, 64);
  assert.equal(at(0xff00, 1)?.bit, 72);
});

test("bits are counted per report ID, nested collections after their parent", () => {
  const fields = inputFields({
    inputReports: [{ reportId: 1, items: [{ usages: [usage(1, 0x30)], reportSize: 8, reportCount: 1 }] }],
    children: [
      { inputReports: [{ reportId: 1, items: [{ usages: [usage(1, 0x31)], reportSize: 8, reportCount: 1 }] }] },
      { inputReports: [{ reportId: 2, items: [{ usages: [usage(1, 0x32)], reportSize: 8, reportCount: 1 }] }] },
    ],
  });
  assert.deepEqual(
    fields.map((f) => [f.report_id, f.usage, f.bit]),
    [
      [1, 0x30, 0],
      [1, 0x31, 8],
      [2, 0x32, 0],
    ],
  );
});

test("each top-level collection is an interface, without the maker or serial number", () => {
  const list = interfacesOf(
    {
      vendorId: 0x046d,
      productId: 0xc547,
      productName: "USB Receiver",
      collections: [
        { usagePage: 0xff00, usage: 1, inputReports: [{ reportId: 0x10 }] },
        { usagePage: 0xff00, usage: 2, inputReports: [{ reportId: 0x11 }] },
      ],
    },
    "webhid-3",
  );
  assert.deepEqual(list[1], {
    vendor_id: 0x046d,
    product_id: 0xc547,
    manufacturer: null,
    product: "USB Receiver",
    usage_page: 0xff00,
    usage: 2,
    interface_number: -1,
    path: "webhid-3/1",
  });
  assert.deepEqual(parsePath("webhid-3/1"), { id: "webhid-3", collection: 1 });
  assert.equal(parsePath("nothing"), null);
  assert.equal(parsePath("webhid-3/x"), null);
});

test("an interface receives only its own reports, numbered ones with their ID first", () => {
  assert.deepEqual([...inputReportIds({ inputReports: [{ reportId: 0x11 }], children: [{ inputReports: [{ reportId: 0x12 }] }] })], [0x11, 0x12]);
  assert.deepEqual([...reportBytes(0x11, new Uint8Array([1, 2]))], [0x11, 1, 2]);
  // Unnumbered reports (an ATK keyboard's) are the data alone, as hidapi reads them.
  assert.deepEqual([...reportBytes(0, new Uint8Array([7, 8]))], [7, 8]);
});
