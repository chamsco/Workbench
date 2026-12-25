const details = "Changed .card in stream.css\nMoved the tabs above the steps";

document.getElementById("details").addEventListener("click", () => {
  const card = document.createElement("div");
  card.className = "card";
  card.id = "more";
  card.innerText = details;
  document.getElementById("stream").append(card);
});
