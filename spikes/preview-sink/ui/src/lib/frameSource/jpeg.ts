/** Mode C2 (`protocol-jpeg`): JPEG over `literaw://frame`, decoded by `createImageBitmap`. */

import { ProtocolFrameSource } from "./qoi";

export class JpegFrameSource extends ProtocolFrameSource {
  readonly kind = "protocol-jpeg" as const;

  protected async decode(bytes: ArrayBuffer) {
    const bmp = await createImageBitmap(new Blob([bytes], { type: "image/jpeg" }), {
      colorSpaceConversion: "none",
      premultiplyAlpha: "none",
    });
    return { px: bmp, release: () => bmp.close() };
  }
}
