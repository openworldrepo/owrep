// What the parts of the workspace ask of each other. The workspace fills it in.
export const hub = {
  /** Opens an address such as `#/r/owr-000001/0`; `beside` puts it into the other half. */
  open() {},
  /** Whether two halves have room. */
  roomy: () => false,
  /** The document that was written in last, if one is open. */
  document: () => null,
  /** A document was renamed or removed. */
  renamed() {},
  closed() {},
};
