"""Generate input to include_bytes! without embedding local build paths."""
import hashlib
import json
from pathlib import Path
import sys
import zlib

source, output = map(Path, sys.argv[1:])
output.mkdir(parents=True, exist_ok=True)
identity = hashlib.sha256()
entries = []
for path in sorted(source.rglob("*")):
    if not path.is_file():
        continue
    name = path.relative_to(source).as_posix()
    data = path.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    identity.update(name.encode() + b"\0" + digest.encode())
    (output / digest).write_bytes(zlib.compress(data, 6))
    entries.append(f'({json.dumps(name, ensure_ascii=False)}, "{digest}", '
                   f'include_bytes!("{digest}")),')
(output / "index.rs").write_text(
    f'const BUNDLE_ID: &str = "{identity.hexdigest()}";\n'
    'const FILES: &[(&str, &str, &[u8])] = &[\n' +
    "\n".join(entries) + "\n];\n", encoding="utf-8")
