"""Prints design/app/guide.css with the network marks filled in, for shoot.mjs."""
import pathlib
import re
import urllib.parse

HERE = pathlib.Path(__file__).parent
css = (HERE.parent / 'tokens.css').read_text() + (HERE / 'guide.css').read_text()
mark = lambda m: "url('data:image/svg+xml," + urllib.parse.quote((HERE.parent / 'logos' / f'{m.group(1)}-mark.svg').read_text().strip(), safe=" =:/") + "')"
print(re.sub(r'MARK\((\w+)\)', mark, css))
