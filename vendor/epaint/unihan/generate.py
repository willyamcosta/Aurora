"""Generate variants.bin from Unicode 17.0.0 Unihan.zip."""

from hashlib import sha256
from pathlib import Path
from struct import pack
from sys import argv
from zipfile import ZipFile

UNIHAN_SHA256 = "f7a48b2b545acfaa77b2d607ae28747404ce02baefee16396c5d2d7a8ef34b5e"


def exclusive_forms(archive: Path) -> list[int]:
    if sha256(archive.read_bytes()).hexdigest() != UNIHAN_SHA256:
        raise ValueError("expected Unicode 17.0.0 Unihan.zip")
    with ZipFile(archive) as unihan:
        lines = unihan.read("Unihan_Variants.txt").decode().splitlines()

    simplified: set[int] = set()
    traditional: set[int] = set()
    for line in lines:
        if not line or line.startswith("#"):
            continue
        source, property_name, targets = line.split("\t")
        if source in targets.split():
            continue
        if property_name == "kTraditionalVariant":
            simplified.add(int(source[2:], 16))
        elif property_name == "kSimplifiedVariant":
            traditional.add(int(source[2:], 16))
    return sorted(
        [character << 1 for character in simplified - traditional]
        + [(character << 1) | 1 for character in traditional - simplified]
    )


if __name__ == "__main__":
    entries = exclusive_forms(Path(argv[1]))
    Path(__file__).with_name("variants.bin").write_bytes(
        b"".join(pack("<I", entry) for entry in entries)
    )
