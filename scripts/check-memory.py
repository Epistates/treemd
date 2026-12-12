"""Regression budget for a document with six overlapping section bodies."""
import json
from pathlib import Path
import resource
import subprocess
import sys
import tempfile
import time

with tempfile.TemporaryDirectory() as directory:
    doc = Path(directory) / "nested.md"
    doc.write_text("".join("#" * i + " Title\n" for i in range(1, 7))
                   + ("a sentence in a paragraph. " * 38 + "\n\n") * 4096)
    start = time.monotonic()
    result = subprocess.run([sys.argv[1], "-q", ".h | count", str(doc)],
                            capture_output=True, check=True, timeout=15)
    elapsed = time.monotonic() - start
    if result.stdout.strip() != b"6":
        raise SystemExit("Unexpected heading count")
    rss = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    mib = rss / (1024 ** 2 if sys.platform == "darwin" else 1024)
    print(json.dumps(dict(input_bytes=doc.stat().st_size, peak_mib=mib, seconds=elapsed)))
    if mib > 96:
        raise SystemExit("Heading count exceeded the 96 MiB regression budget")
