"""Dev-only: extract the largest embedded JPEG preview from each RAW (CC0 test set).
Usage: python -I extract_previews.py <raw_dir> <out_dir>   (out_dir is outside the repo)"""
import io, re, sys, pathlib
from PIL import Image

def best_jpeg(data: bytes):
    best = None
    for m in re.finditer(b"\xff\xd8\xff", data):
        s = m.start()
        e = data.find(b"\xff\xd9", s + 1000)
        # walk to the last EOI before next SOI-run is expensive; try a few EOIs
        tries = 0
        while e != -1 and tries < 4:
            blob = data[s:e + 2]
            if best is None or len(blob) > len(best[0]):
                try:
                    im = Image.open(io.BytesIO(blob)); im.load()
                    if best is None or im.width * im.height > best[1].width * best[1].height:
                        best = (blob, im)
                except Exception:
                    pass
            e = data.find(b"\xff\xd9", e + 2); tries += 1
    return best

def main(raw_dir, out_dir):
    out = pathlib.Path(out_dir); out.mkdir(parents=True, exist_ok=True)
    for p in sorted(pathlib.Path(raw_dir).iterdir()):
        r = best_jpeg(p.read_bytes())
        if not r:
            print("no preview:", p.name); continue
        name = re.sub(r"[^A-Za-z0-9]+", "_", p.stem)[:40] + ".jpg"
        (out / name).write_bytes(r[0])
        print(name, r[1].size)

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
