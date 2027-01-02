"""Builds overgrove-client.jar from an installed Minecraft 26.4.1 with Fabric. No downloads."""
import os, pathlib, shutil, subprocess, sys, tempfile, zipfile

here = pathlib.Path(__file__).resolve().parent
game = pathlib.Path(os.environ.get("OVERGROVE_HOME") or pathlib.Path(os.environ["APPDATA"]) / "Overgrove")
javac = os.environ.get("JAVAC") or str(game / "java/java-runtime-epsilon/bin/javac.exe")
libs = game / "libraries"
# the folder also holds older games' LWJGL, which would be found first and is not what 26.4.1 runs with
cp = [game / "versions/26.4.1/26.4.1.jar", *(p for p in sorted(libs.rglob("*.jar")) if not ("lwjgl" in p.name and "-3.3." in p.name))]
sources = sorted((here / "src").rglob("*.java"))

with tempfile.TemporaryDirectory() as tmp:
    out = pathlib.Path(tmp) / "classes"
    args = pathlib.Path(tmp) / "args"
    quoted = lambda s: '"' + str(s).replace("\\", "/") + '"'
    args.write_text("\n".join(["-proc:none", "-g:none", "--release", "25", "-encoding", "utf-8",
                               "-d", quoted(out), "-cp", quoted(os.pathsep.join(map(str, cp))),
                               *map(quoted, sources)]), encoding="utf-8")
    if subprocess.run([javac, "@" + str(args)]).returncode:
        sys.exit(1)
    files = {p.relative_to(out).as_posix(): p.read_bytes() for p in out.rglob("*.class")}
    for name in ("fabric.mod.json", "overgrove.mixins.json"):
        files[name] = (here / name).read_bytes().replace(b"\r\n", b"\n")
    for name in ("features.json", "rules.json"):
        files["assets/overgrove/" + name] = (here / name).read_bytes().replace(b"\r\n", b"\n")
    for p in (here / "assets").iterdir():
        files["assets/overgrove/" + p.name] = p.read_bytes()

fonts = here.parent / "assets/fonts"
for face in ("regular", "semibold"):
    files[f"assets/overgrove/font/inter-{face}.ttf"] = (fonts / f"Inter-{face.title() if face == 'regular' else 'SemiBold'}.ttf").read_bytes()
files["assets/overgrove/font/inter-license.txt"] = (fonts / "Inter-LICENSE.txt").read_bytes().replace(b"\r\n", b"\n")

jar = here / "overgrove-client.jar"
with zipfile.ZipFile(jar, "w") as z:
    # fixed time and order, so the same sources give the same file
    for name in sorted(files):
        info = zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0))
        info.compress_type = zipfile.ZIP_DEFLATED
        info.create_system = 0
        z.writestr(info, files[name], compresslevel=9)
print(jar, jar.stat().st_size, "bytes")
