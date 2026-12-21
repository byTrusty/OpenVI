import importlib.metadata
import pathlib
import shutil
import sys

out = pathlib.Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
for package in ("pillow", "numpy", "pyinstaller", "pyinstaller-hooks-contrib"):
    distribution = importlib.metadata.distribution(package)
    for item in distribution.files or ():
        if "license" in str(item).lower() or "copying" in str(item).lower():
            source = pathlib.Path(distribution.locate_file(item))
            if source.is_file():
                name = package + "_" + str(item).replace("/", "_").replace("\\", "_")
                shutil.copyfile(source, out / name)
for candidate in (pathlib.Path(sys.base_prefix) / "LICENSE.txt", pathlib.Path(sys.base_prefix) / "LICENSE"):
    if candidate.is_file():
        shutil.copyfile(candidate, out / "Python.txt")
        break
else:
    raise SystemExit("Python license is missing")
