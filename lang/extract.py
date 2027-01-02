"""Writes lang/en.json from the words in the source. Standard library only: python lang/extract.py"""
import json, pathlib, re

root = pathlib.Path(__file__).resolve().parent.parent
# A comment, a raw string, a char, or a string: only the last is wanted.
TOKEN = re.compile(r'''//[^\n]*|/\*.*?\*/|\br(\#*)".*?"\1|b?'(?:\\[^']+|[^\\'])'|(?P<s>b?"(?:\\.|[^"\\])*")''', re.S)
ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0"}
# Starts like a phrase, but is a name, a type, a script word or a protocol.
NOT = re.compile(r"^(SF |Inter$|Software\\|User-Agent|Content-Type|Bearer|Accept$|GPU |OG[A-Z]*\d|--|[A-Z0-9_]+=?\W?$|[A-Za-z]+[A-Z][a-z]*[A-Z]\w*$)")


def unescape(s):
    s = re.sub(r"\\\r?\n\s*", "", s)
    s = re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m[1], 16)), s)
    return re.sub(r"\\(.)", lambda m: ESCAPES.get(m[1], m[1]), s).replace("\r\n", "\n")


def words(s):
    if NOT.search(s) or not re.search(r"[A-Za-z]{2}", s):
        return False
    if re.search(r"://|\\|\.(json|png|jar|exe|txt|log|zip|dat)\b", s):
        return False
    return s.lstrip()[:1].isupper() and (" " in s or "/" not in s)


# Shown, but not found below: names of tabs made from code, and a hint that starts small.
keys = {"Content", "Options", "e.g. Survival, Modpacks", "hour", "hours", "minute", "minutes", "under 1 MB", "settings", "the server list", "1 world", "1 setting is different"}
# What the Client tab shows of the mod's own list.
client = json.loads((root / "client" / "features.json").read_text(encoding="utf-8"))
keys.update(client["categories"])
keys.update(f[k] for f in client["features"] if f.get("ready", True) for k in ("name", "about"))
keys.update(p[k] for p in json.loads((root / "lists" / "packs.json").read_text(encoding="utf-8")) for k in ("name", "about", "note") if k in p)
# core has no tf!, but its sentences without values are looked up as they are shown.
for file in sorted([*(root / "src").rglob("*.rs"), *(root / "core" / "src").rglob("*.rs")]):
    if file.name == "lang.rs":
        continue
    code = file.read_text(encoding="utf-8")
    test = re.search(r"#\[cfg\(test\)\]\s*mod ", code)
    code = code[: test.start()] if test else code
    for m in TOKEN.finditer(code):
        s = m["s"]
        if not s or s.startswith("b"):
            continue
        s = unescape(s[1:-1])
        before = code[max(0, m.start() - 40) : m.start()]
        if re.search(r"tf!\(\s*$", before):
            keys.add(s)
        elif re.search(r"\bcount\([^;\"]*,\s*$", before):
            keys.update((f"1 {s}", f"{{0}} {s}s"))
        elif not re.search(r"(w!|env!|include_str!|expect|panic!|format!|write!|println!|var_os|var)\(\s*&?$", before) and words(s):
            keys.add(s)

out = json.dumps({k: k for k in sorted(keys)}, ensure_ascii=False, indent=1)
(root / "lang" / "en.json").write_text(out + "\n", encoding="utf-8", newline="\n")
print(len(keys), "texts")
