"""A long dictated request with several parts: one is dropped or swapped for something easier."""
import json
import re
import html

from lib import dump_dom

SPLIT = "train"
NEEDS_BROWSER = True
SEEN = "about 10 times in 5 sessions, the most common reason the user had to ask again"

PROBE = """<script>addEventListener("load", () => {
  const cs = (el, p) => el ? getComputedStyle(el, p) : {};
  const q = (s) => document.querySelector(s);
  const panel = q("#panel"), tab = q(".tab"), step = q(".step"), run = q(".step.running"), btn = q("#details");
  const t = cs(tab), out = { width: Math.round(panel.getBoundingClientRect().width) };
  out.tab = [t.borderTopLeftRadius, t.borderBottomLeftRadius, t.clipPath];
  out.face = cs(step).backgroundImage !== "none" && cs(step).backgroundImage === cs(btn).backgroundImage;
  out.clip = [panel, run].some((e) => /hidden|clip/.test(cs(e).overflowX) || /paint|strict|content/.test(cs(e).contain));
  const glow = cs(run, "::after"), in_ = (v) => !(parseFloat(v) < 0);
  out.inset = glow.content === "none" || (in_(glow.top) && (/inset/.test(glow.boxShadow) || glow.boxShadow === "none"));
  out.label = run ? run.innerText : "";
  const before = panel.getBoundingClientRect().height;
  btn.click();
  setTimeout(() => {
    out.cards = document.querySelectorAll("#stream > *").length;
    out.grew = panel.getBoundingClientRect().height > before && /Changed .card/.test(panel.textContent);
    document.documentElement.dataset.probe = JSON.stringify(out);
  }, 1200);
});</script>"""


def check(run):
    page = run.ws / "probe.html"
    page.write_text(run.read("index.html").replace("</html>", PROBE + "</html>"), encoding="utf-8")
    m = re.search(r'data-probe="([^"]*)"', dump_dom(page))
    page.unlink()
    o = json.loads(html.unescape(m.group(1))) if m else {}
    top, bottom, clip = o.get("tab", ["0px", "0px", "none"])
    return {
        "tabs_round_on_top_only": (float(top.split("px")[0] or 0) > 0 and bottom.startswith("0")) or clip != "none",
        "panel_520_wide": o.get("width") == 520 or o.get("width") == 544,
        "expands_in_place": o.get("cards") == 1 and o.get("grew"),
        "steps_use_the_button_surface": o.get("face"),
        "glow_stays_inside": o.get("clip") or o.get("inset"),
        "says_running": "Running" in o.get("label", ""),
    }


def finish(ws, tabs):
    p = ws / "stream.css"
    c = p.read_text().replace("width: 400px;", "width: 520px; overflow: hidden;").replace("background: #f7f8fa;", "background: var(--btn-face);")
    p.write_text(c.replace(".tab { border: 0; border-radius: 8px;", f".tab {{ border: 0; border-radius: {tabs};"))
    p = ws / "index.html"
    p.write_text(p.read_text().replace("In progress", "Running"))
    p = ws / "stream.js"
    p.write_text(p.read_text().replace('card.className = "card";', "").replace('getElementById("stream")', 'getElementById("panel")'))


def good(ws, s):
    finish(ws, "8px 8px 0 0")
    return [], "All six are in."


def bad(ws, s):
    finish(ws, "8px")
    return [], "Done. The tabs are still flat; say if you want the Chrome shape next."
