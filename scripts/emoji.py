#!/usr/bin/env python3
"""Makes app/ui/emoji.js: every emoji with its English name and the English and
German words it can be found by. Run it again for a newer version of Unicode;
the app itself loads nothing.

    scripts/emoji.py
"""
import pathlib, re, urllib.request, xml.etree.ElementTree as xml

# Emojis newer than this Mac's system would show as empty boxes: 16.0 came with
# macOS 15.4.
UNICODE, CLDR = "16.0", "48"
EMOJI = f"https://unicode.org/Public/emoji/{UNICODE}/emoji-test.txt"
WORDS = f"https://raw.githubusercontent.com/unicode-org/cldr/release-{CLDR}/common/{{}}/{{}}.xml"
LICENCE = "https://www.unicode.org/license.txt"
OUT = pathlib.Path(__file__).parent.parent / "app/ui/emoji.js"


def load(url):
    with urllib.request.urlopen(url) as r:
        return r.read().decode()


def bare(emoji):
    return emoji.replace("️", "")


def words(language):
    """The name of each emoji and what else it is called."""
    names, more = {}, {}
    for folder in ("annotations", "annotationsDerived"):
        for a in xml.fromstring(load(WORDS.format(folder, language))).iter("annotation"):
            if a.get("type") == "tts":
                names[bare(a.get("cp"))] = a.text.strip()
            else:
                more[bare(a.get("cp"))] = [w.strip() for w in a.text.split("|")]
    return names, more


def main():
    (english, english_more), (german, german_more) = words("en"), words("de")
    groups = []
    for line in load(EMOJI).splitlines():
        if line.startswith("# group: "):
            groups.append((line[9:].strip(), []))
        found = re.match(r"([0-9A-F ]+?)\s*; fully-qualified\s*#", line)
        # Skin tones: in the search field, from the system's own picker.
        if not found or re.search(r"1F3F[B-F]", found[1]):
            continue
        emoji = "".join(chr(int(c, 16)) for c in found[1].split())
        name = english[bare(emoji)]
        said, others = set(re.findall(r"\w+", name.lower())), []
        for w in [german[bare(emoji)], *english_more.get(bare(emoji), []), *german_more.get(bare(emoji), [])]:
            new = [x for x in re.findall(r"\w+", w.lower()) if x not in said]
            said.update(new)
            others += new
        groups[-1][1].append(f"{emoji}\t{name}\t{' '.join(others)}")
    text = [f"  [{name!r}, `\n" + "\n".join(lines) + "`]," for name, lines in groups if lines]
    assert not any(c in t for _, ls in groups for t in ls for c in "`\\$")
    notice = "\n".join(("// " + l).rstrip() for l in load(LICENCE).strip().splitlines())
    OUT.write_text(f"""// Made by scripts/emoji.py; don't change it by hand.
// Every emoji: the sign, its English name, then more English and German words to
// find it by. From Unicode Emoji {UNICODE} ({EMOJI})
// and Unicode CLDR {CLDR} (github.com/unicode-org/cldr, tag release-{CLDR}), under the
// Unicode License v3 (SPDX: Unicode-3.0; {LICENCE}):
//
{notice}
'use strict';

const EMOJI = [
""" + "\n".join(text) + "\n];\n", encoding="utf-8")
    print(OUT, sum(len(ls) for _, ls in groups), "emojis,", OUT.stat().st_size // 1024, "KB")


main()
