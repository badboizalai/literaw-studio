// Rows of the Info panel (SPEC-U02 REQ-U02-17). Unit labels are not translated (i18n/format.ts).
import { formatBytes, formatDate, formatNumber } from "../i18n/format";
import type { MessageKey } from "../i18n/keys.gen";
import type { ImageMetaView_Serialize as Meta } from "../ipc/bindings";

/** `value` is shown as is; `key` is translated; neither means the file has no such field. */
export type MetaRow = { id: string; value?: string; key?: MessageKey };

export function formatMeta(meta: Meta, intl: string): MetaRow[] {
  const num = (v: number | null) => (v === null ? undefined : formatNumber(v, intl));
  const unit = (v: number | null, suffix: string) => (v === null ? undefined : `${num(v)} ${suffix}`);
  const text = (v: string | null) => v || undefined;
  const option = (prefix: string, v: string | null) =>
    v === null ? undefined : (`common.library_info_value.${prefix}_${v}` as MessageKey);

  // "YYYY-MM-DDTHH:MM:SS" is camera wall-clock time: never shift it to the machine's zone.
  const at = meta.capturedAt;
  const captured = at
    ? [
        formatDate(new Date(+at.slice(0, 4), +at.slice(5, 7) - 1, +at.slice(8, 10)), intl),
        at.slice(11, 16),
        meta.tzOffset,
      ].filter(Boolean).join(" ")
    : undefined;

  const { shutterNum: n, shutterDen: d } = meta;
  const shutter = n && d ? (n < d ? `1/${Math.round(d / n)} s` : `${formatNumber(n / d, intl)} s`) : undefined;
  const { minFocalMm: min, maxFocalMm: max } = meta;

  const rows: MetaRow[] = [
    { id: "filename", value: meta.filename },
    { id: "file_size", value: meta.sizeBytes === null ? undefined : formatBytes(meta.sizeBytes, intl) },
    { id: "captured_at", value: captured },
    { id: "make", value: text(meta.make) },
    { id: "model", value: text(meta.model) },
    { id: "lens_make", value: text(meta.lensMake) },
    { id: "lens_model", value: text(meta.lensModel) },
    { id: "focal_range", value: min === null ? undefined : `${num(min)}${max !== null && max !== min ? `–${num(max)}` : ""} mm` },
    { id: "iso", value: meta.iso === null ? undefined : String(meta.iso) },
    { id: "shutter", value: shutter },
    { id: "aperture", value: meta.fNumber === null ? undefined : `f/${num(meta.fNumber)}` },
    { id: "focal", value: unit(meta.focalMm, "mm") },
    { id: "focal_35mm", value: unit(meta.focal35mm, "mm") },
    { id: "bias", value: unit(meta.biasEv, "EV") },
    { id: "metering", key: option("metering", meta.metering) },
    { id: "flash", key: option("flash", meta.flashFired === null ? null : meta.flashFired ? "fired" : "off") },
    { id: "wb_mode", key: option("wb", meta.wbMode) },
    { id: "dimensions", value: meta.width && meta.height ? `${meta.width} × ${meta.height}` : undefined },
    { id: "orientation", value: meta.orientation === null ? undefined : String(meta.orientation) },
    { id: "rating", value: String(meta.rating) },
    { id: "label", key: option("label", meta.label) },
    { id: "artist", value: text(meta.artist) },
    { id: "copyright", value: text(meta.copyright) },
    { id: "iptc_caption", value: text(meta.iptcCaption) },
    { id: "iptc_keywords", value: text(meta.iptcKeywords.join(", ")) },
    { id: "iptc_location", value: text(meta.iptcLocation) },
    { id: "fuji_dr", value: meta.fujiDr === null ? undefined : `DR${meta.fujiDr}` },
    { id: "fuji_film_sim", value: text(meta.fujiFilmSim) },
  ];

  // Location and serials get no row at all until the host was asked for them.
  if (meta.gps && meta.gps.lat !== null && meta.gps.lon !== null) {
    const degrees = new Intl.NumberFormat(intl, { maximumFractionDigits: 6 });
    const altitude = meta.gps.altM === null ? "" : `, ${unit(meta.gps.altM, "m")}`;
    rows.push({ id: "gps", value: `${degrees.format(meta.gps.lat)}, ${degrees.format(meta.gps.lon)}${altitude}` });
  }
  if (meta.bodySerial) rows.push({ id: "body_serial", value: meta.bodySerial });
  if (meta.lensSerial) rows.push({ id: "lens_serial", value: meta.lensSerial });
  return rows;
}
