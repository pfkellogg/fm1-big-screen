#!/usr/bin/env python3
"""make_pdf.py: the FM-1 Big Screen user manual as PDFs, one per language.

manual.en.json is the English source (structured: chapters of entries, numbered 1..N across the whole manual).
i18n/manual.<lang>.json holds each translation, with the same entries in the same order, so number N is the same
function in every language. UI names come from the app's own tables (fm1-mirror: src/i18n/es.rs, fr.rs and
lang/<lang>.json): {{Label}} in a text becomes the app's wording in that language (English when the app has none),
and an entry whose "ui" label the app doesn't translate is named "<translation> (<English label>)".

Usage: python3 make_pdf.py [en es pt fr de it ja ru]   (default: all that exist). Writes build/*.html, out/*.pdf
with headless Chrome (no window)."""
import html, json, re, subprocess, sys
from pathlib import Path

H = Path(__file__).resolve().parent
APP = Path.home() / "claude-apps/repos/fm1-mirror"
CHROME = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
LANGS = ["en", "es", "pt", "fr", "de", "it", "ja", "ru"]
EN = json.loads((H / "manual.en.json").read_text())


def app_table(lang):
    if lang == "en":
        return {}
    rs = APP / "src/i18n" / f"{lang}.rs"
    if rs.exists():
        # Rust string escapes: \u{00B7}, \", \\, \n
        un = lambda s: re.sub(r'\\u\{([0-9a-fA-F]+)\}|\\(.)', lambda m: chr(int(m.group(1), 16)) if m.group(1) else {"n": "\n", "t": "\t"}.get(m.group(2), m.group(2)), s)
        pairs = re.findall(r'\(\s*"((?:[^"\\]|\\.)*)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*\)', rs.read_text())
        return {un(k): un(v) for k, v in pairs}
    return json.loads((APP / "lang" / f"{lang}.json").read_text())


e = lambda s: html.escape(str(s))


def render(lang):
    M = EN if lang == "en" else json.loads((H / "i18n" / f"manual.{lang}.json").read_text())
    T = app_table(lang)
    L, meta = M["labels"], M["meta"]

    def ui(label):  # the app's own wording for an on-screen label
        return T.get(label, label)

    def txt(s):  # escape, with {{Label}} as the app's word in bold
        out, last = [], 0
        for m in re.finditer(r"\{\{(.+?)\}\}", s):
            out.append(e(s[last:m.start()]))
            out.append(f"<b class=ui>{e(ui(m.group(1)))}</b>")
            last = m.end()
        out.append(e(s[last:]))
        return "".join(out)

    en_entries = [x for c in EN["chapters"] for x in c["entries"]]
    n, toc, body = 0, [], []
    for ci, ch in enumerate(M["chapters"]):
        a = n + 1
        items = []
        for x in ch["entries"]:
            n += 1
            label = en_entries[n - 1]["ui"]
            if lang == "en" or not label or x["name"].strip() == label.strip():
                name = e(x["name"])
            elif label in T:
                name = e(T[label])
            else:
                name = f'{e(x["name"])} <span class=en>({e(label)})</span>'
            items.append(f'''<div class=entry><div class=num>{n}</div><div class=body>
<div class=name>{name}</div>
<div class=where><span class=wl>{e(L["where"])}:</span> {txt(x["where"])}</div>
<p>{txt(x["text"])}</p></div></div>''')
        rng = L["numbers"].format(a=a, b=n)
        toc.append(f'<li><span class=tt>{ci + 1}. {e(ch["title"])}</span> <span class=tr>{e(rng)}</span></li>')
        body.append(f'<section class=chapter><h2><span class=cn>{ci + 1}</span> {e(ch["title"])}</h2>'
                    f'<div class=range>{e(rng)}</div>{"".join(items)}</section>')
    gs = "".join(f'<h3>{e(g["h"])}</h3><p>{e(g["p"])}</p>' for g in M["getting_started"])
    sc = "".join(f'<tr><td class=k>{e(k)}</td><td>{e(v)}</td></tr>' for k, v in M["shortcuts"])
    ts = "".join(f'<div class=ts><div class=q>{e(q)}</div><p>{e(a)}</p></div>' for q, a in M["troubleshooting"])
    img = (H / "img" / "new-look-app.jpg")
    pic = f'<figure><img src="{img.as_uri()}"><figcaption>{e(L["picture_caption"])}</figcaption></figure>' if img.exists() else ""
    doc = f'''<!DOCTYPE html><html lang={lang}><head><meta charset=utf-8><title>{e(meta["title"])} — {e(meta["subtitle"])} ({lang.upper()})</title>
<style>{CSS}</style></head><body>
<section class=cover>
 <div><h1>{e(meta["title"])}</h1><div class=sub>{e(meta["subtitle"])}</div>
 <div class=ver>{e(L["version"])} {e(meta["version"])} · {e(meta["date"])}</div>
 <div class=plat>{e(meta["platforms"])}</div></div>
 <div><div class=by>{e(meta["by"])}</div><div class=na>{e(meta["not_affiliated"])}</div></div>
</section>
<section class=page><h2>{e(L["contents"])}</h2>
<ol class=toc><li><span class=tt>{e(L["getting_started"])}</span></li>{"".join(toc)}
<li><span class=tt>{e(L["shortcuts"])}</span></li><li><span class=tt>{e(L["troubleshooting"])}</span></li></ol>
<p class=total>{e(L["total"].format(n=n))}</p><p class=how>{e(L["how_to_read"])}</p></section>
<section class=page><h2>{e(L["getting_started"])}</h2>{gs}{pic}</section>
<section class=page><h1 class=part>{e(L["functions"])}</h1>{"".join(body)}</section>
<section class=page><h2>{e(L["shortcuts"])}</h2><table class=sc><tr><th>{e(L["key"])}</th><th>{e(L["does"])}</th></tr>{sc}</table>
<h2 class=gap>{e(L["troubleshooting"])}</h2>{ts}
<div class=support><p class=s1>{e(L["support"])}</p><p class=s2>{e(L["kofi"])}</p>
<p>{e(L["thanks"])} · {e(meta["contact"])}</p></div></section>
</body></html>'''
    (H / "build").mkdir(exist_ok=True)
    f = H / "build" / f"manual-{lang}.html"
    f.write_text(doc)
    out = H / "out" / f"FM-1-Big-Screen-Manual-{lang.upper()}.pdf"
    out.parent.mkdir(exist_ok=True)
    subprocess.run([CHROME, "--headless=new", "--disable-gpu", "--no-pdf-header-footer", "--allow-file-access-from-files",
                    f"--user-data-dir={H / '.chrome'}", f"--print-to-pdf={out}", f.as_uri()],
                   check=True, capture_output=True)
    print(lang, n, "functions ->", out)


CSS = """
@page { size: Letter; margin: 0.7in 0.75in 0.8in; @bottom-center { content: counter(page); font-size: 12pt; color: #000; } }
@page :first { margin: 0; @bottom-center { content: none; } }
* { box-sizing: border-box; }
body { font-family: -apple-system, "Helvetica Neue", Helvetica, Arial, sans-serif; font-size: 14pt; line-height: 1.5; color: #000; }
html[lang=ja] body { font-family: "Hiragino Kaku Gothic Pro", "Hiragino Kaku Gothic ProN", "Hiragino Sans", sans-serif; line-height: 1.65; }
h1, h2, h3 { line-height: 1.2; margin: 0 0 .4em; color: #000; }
h2 { font-size: 22pt; margin-top: .2em; padding-bottom: 4px; border-bottom: 3px solid #000; }
h3 { font-size: 16pt; margin-top: 1em; }
p { margin: .3em 0 .7em; }
.page { page-break-before: always; }
.cover { height: 11in; margin: 0; padding: 1.3in 1in 1.1in; background: #000; color: #fff; display: flex; flex-direction: column;
  justify-content: space-between; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
.cover .k { color: #ffd21f; font-weight: 700; letter-spacing: .14em; font-size: 15pt; }
.cover h1 { font-size: 52pt; color: #ffd21f; margin: 0; }
.cover .sub { font-size: 34pt; font-weight: 700; margin-top: .1em; }
.cover .ver { font-size: 18pt; margin-top: 1.2em; }
.cover .plat { font-size: 16pt; color: #e6e6e6; margin-top: .3em; }
.cover .by { font-size: 18pt; font-weight: 700; }
.cover .na { font-size: 13pt; color: #e6e6e6; margin-top: .6em; max-width: 6in; }
.toc { list-style: none; padding: 0; font-size: 14pt; }
.toc li { display: flex; justify-content: space-between; border-bottom: 1px dotted #666; padding: 5px 0; }
.toc .tt { font-weight: 700; } .toc .tr { color: #222; white-space: nowrap; padding-left: 12px; }
.total { font-size: 15pt; font-weight: 700; margin-top: 1em; } .how { font-size: 13pt; }
figure { margin: 1em 0 0; } figure img { width: 100%; border: 2px solid #000; border-radius: 6px; }
figcaption { font-size: 13pt; margin-top: .3em; }
.part { font-size: 28pt; margin-bottom: .6em; }
.chapter { margin-top: 1.4em; }
.chapter h2 { page-break-after: avoid; break-after: avoid; }
.chapter h2 .cn { display: inline-block; background: #000; color: #ffd21f; padding: 0 10px; border-radius: 6px; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
.range { font-size: 13pt; font-weight: 700; margin: -.2em 0 .6em; page-break-after: avoid; break-after: avoid; }
.entry { display: flex; gap: 14px; padding: 10px 0 8px; border-top: 1px solid #999; break-inside: avoid; page-break-inside: avoid; }
.num { flex: 0 0 auto; min-width: 52px; height: 40px; padding: 0 6px; border-radius: 8px; background: #000; color: #ffd21f; font-size: 19pt; font-weight: 800;
  display: flex; align-items: center; justify-content: center; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
.body { flex: 1; } .name { font-size: 17pt; font-weight: 800; line-height: 1.25; }
.name .en { font-weight: 600; font-size: 14pt; color: #222; }
.where { font-size: 13pt; margin-top: 3px; } .wl { font-weight: 700; }
.entry p { margin: .3em 0 0; }
b.ui { font-weight: 800; }
table.sc { width: 100%; border-collapse: collapse; font-size: 14pt; }
table.sc th, table.sc td { border: 2px solid #000; padding: 6px 10px; text-align: left; vertical-align: top; }
table.sc th { background: #000; color: #ffd21f; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
table.sc td.k { font-weight: 800; white-space: nowrap; width: 34%; font-family: Menlo, monospace; font-size: 13pt; }
.gap { margin-top: 1.2em; }
.ts { break-inside: avoid; margin-bottom: .5em; } .ts .q { font-weight: 800; }
.support { margin-top: 1.5em; padding: 16px 20px; border: 3px solid #000; border-radius: 10px; break-inside: avoid; text-align: center; }
.support .s1 { font-size: 17pt; font-weight: 800; } .support .s2 { font-size: 20pt; font-weight: 800; }
"""

if __name__ == "__main__":
    want = sys.argv[1:] or [l for l in LANGS if l == "en" or (H / "i18n" / f"manual.{l}.json").exists()]
    for l in want:
        render(l)
