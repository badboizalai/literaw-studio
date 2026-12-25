# Lensfun lens database

The `*.xml` files in this folder are the lens database of the Lensfun project. They are data, not part
of the LiteRAW Studio program, and have their own licence.

- Work: Lensfun database, release 0.3.4 (`data/db/*.xml`)
- Authors: the Lensfun project and everyone who sent lens profiles for the database; originally
  based on the open-source ptlens database by Tom Niemann
- Project: https://lensfun.github.io/ · https://github.com/lensfun/lensfun
- Source archive: https://codeload.github.com/lensfun/lensfun/tar.gz/refs/tags/v0.3.4
- SHA-256 of the archive: `dafb39c08ef24a0e2abd00d05d7341b1bf1f0c38bfcd5a4c69cf5f0ecb6db112`
- Licence: Creative Commons Attribution-ShareAlike 3.0 Unported (CC BY-SA 3.0), full text in
  `LICENSE.txt` · https://creativecommons.org/licenses/by-sa/3.0/
- Changes: none; every file is byte-identical to the release (`SHA256SUMS`)

A changed version of these files must be shared under the same licence. No Lensfun library code
(LGPL-3.0) is included or linked: LiteRAW Studio reads the files with its own parser.

To use your own or newer profiles, put `*.xml` files in `%APPDATA%\LiteRAW\lensfun-db\`; they take
priority over the ones here.
