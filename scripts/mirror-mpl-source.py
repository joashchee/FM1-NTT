#!/usr/bin/env python3
"""Rebuilds bundled-firmware/haunted-fm1/source/fm1-base-e35f7e2.tar.gz, the MPL-2.0 source the bundled Haunted FM-1 binaries were built on (fm1-base at the
pinned commit with felucca-bsp, its submodule, in place as bsp/), from the two upstream archives, byte for byte the same each time (sorted names, fixed times,
no owners, gzip without a time). Standard library only; reads the two files, writes one, fetches nothing.

    curl -L -o fm1-base.tar.gz https://codeload.github.com/charlesvestal/fm1-base/tar.gz/e35f7e2c6904ff1a3eed10035474c8cf089c0b88
    curl -L -o bsp.tar.gz https://codeload.github.com/hugelton/felucca-bsp/tar.gz/33cac693903e753e8783baeed05c19cadfb04812
    scripts/mirror-mpl-source.py fm1-base.tar.gz bsp.tar.gz OUT.tar.gz

It prints the SHA-256, which must equal the one in bundled-firmware/haunted-fm1/SOURCES.md.
"""
import gzip
import hashlib
import io
import sys
import tarfile

TOP = "fm1-base-e35f7e2"
MTIME = 1763251200  # 2025-11-16 00:00 UTC, fixed


def members(path, sub):
    """(name in the new archive, bytes, executable) for each regular file of an upstream archive, its first folder replaced."""
    out = []
    with tarfile.open(path, "r:gz") as t:
        for m in t.getmembers():
            if not m.isfile():
                continue
            rel = m.name.split("/", 1)[1] if "/" in m.name else m.name
            if not sub and (rel == "bsp" or rel.startswith("bsp/")):
                continue  # the submodule's empty folder in fm1-base's archive; felucca-bsp goes there
            data = t.extractfile(m).read()
            out.append(("/".join(x for x in (TOP, sub, rel) if x), data, bool(m.mode & 0o111)))
    return out


def build(base, bsp):
    files = sorted(members(base, "") + members(bsp, "bsp"))
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w", format=tarfile.PAX_FORMAT) as t:
        for name, data, exe in files:
            ti = tarfile.TarInfo(name)
            ti.size, ti.mtime, ti.mode = len(data), MTIME, 0o755 if exe else 0o644
            ti.uid = ti.gid = 0
            ti.uname = ti.gname = ""
            t.addfile(ti, io.BytesIO(data))
    gz = io.BytesIO()
    with gzip.GzipFile(fileobj=gz, mode="wb", mtime=0, filename="") as g:
        g.write(buf.getvalue())
    return gz.getvalue(), len(files)


def main(argv):
    if len(argv) != 4:
        print(__doc__)
        return 2
    data, n = build(argv[1], argv[2])
    with open(argv[3], "wb") as f:
        f.write(data)
    print("%s  %s (%d files, %d bytes)" % (hashlib.sha256(data).hexdigest(), argv[3], n, len(data)))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
