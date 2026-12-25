const $ = (id) => document.getElementById(id);
const settings = $("settings");

$("open-settings").addEventListener("click", () => { settings.hidden = false; });
$("close-settings").addEventListener("click", () => { settings.hidden = true; });
document.addEventListener("keydown", (e) => { if (e.key === "Escape") settings.hidden = true; });

for (const tab of document.querySelectorAll("nav button")) {
  tab.addEventListener("click", () => {
    for (const other of document.querySelectorAll("nav button")) {
      other.classList.toggle("active", other === tab);
      $(other.dataset.tab).hidden = other !== tab;
    }
  });
}

$("save").addEventListener("click", () => { $("status").textContent = "Saved"; });
