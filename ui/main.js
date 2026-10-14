// Interface do Ninho. Toda a lógica fica no Rust; aqui só desenhamos o
// estado (snapshot) e chamamos os comandos.

const { invoke } = window.__TAURI__.core;
const $ = (sel) => document.querySelector(sel);

let state = null;
let busy = false;

const KIND = {
  laravel: "Laravel",
  symfony: "Symfony",
  wordpress: "WordPress",
  php: "PHP",
  static: "Estático",
};

function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === "class") node.className = v;
    else if (k.startsWith("on")) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v);
  }
  for (const c of children.flat()) {
    if (c != null && c !== false) node.append(c);
  }
  return node;
}

let toastTimer;
function toast(message, isError = false) {
  const t = $("#toast");
  t.textContent = message;
  t.className = "toast" + (isError ? " error" : "");
  t.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => (t.hidden = true), isError ? 9000 : 3500);
}

async function run(label, fn) {
  if (busy) return;
  busy = true;
  document.querySelectorAll("button").forEach((b) => (b.disabled = true));
  try {
    const result = await fn();
    const errors = Array.isArray(result) ? result : [];
    if (errors.length) toast(errors.join("\n"), true);
    else if (label) toast(label);
  } catch (e) {
    toast(String(e), true);
  } finally {
    busy = false;
    document.querySelectorAll("button").forEach((b) => (b.disabled = false));
    await refresh();
  }
}

function renderWarnings() {
  const box = $("#warnings");
  box.replaceChildren(...state.warnings.map((w) => el("p", {}, w)));
  box.hidden = state.warnings.length === 0;
}

function renderServices() {
  const list = $("#services");
  list.replaceChildren(
    ...state.services.map((s) => {
      const st = s.status.state;
      const running = st === "running";
      const missing = st === "missing";
      const meta = el(
        "div",
        { class: "meta" },
        missing ? "não instalado" : s.version,
        s.port ? ` · porta ${s.port}` : "",
        running && s.url
          ? el("a", { href: "#", onclick: (e) => { e.preventDefault(); invoke("open_url", { url: s.url }); } }, "abrir")
          : null,
      );
      const action = missing
        ? el("button", { class: "small", onclick: () => openPath(state.root + "/bin") }, "Pasta bin")
        : el(
            "button",
            {
              class: "small",
              onclick: () =>
                run(null, () => invoke(running ? "stop_service" : "start_service", { id: s.id })),
            },
            running ? "Parar" : "Iniciar",
          );
      return el(
        "li",
        { class: "service" },
        el("span", { class: `dot ${st}` }),
        el("div", {}, el("div", { class: "name" }, s.label), meta),
        action,
        st === "crashed" ? el("div", { class: "err" }, s.status.detail) : null,
      );
    }),
  );
}

function renderProjects() {
  const box = $("#projects");
  if (state.projects.length === 0) {
    box.replaceChildren(
      el(
        "div",
        { class: "empty" },
        "Nenhum projeto ainda.", el("br"),
        "Crie um acima ou coloque uma pasta em ", el("code", {}, "www/"), ".",
      ),
    );
    return;
  }
  box.replaceChildren(
    ...state.projects.map((p) =>
      el(
        "article",
        { class: "project" },
        el("div", { class: "title" }, el("strong", {}, p.name), el("span", { class: "badge" }, KIND[p.kind] ?? p.kind)),
        el("div", { class: "domain" }, p.domain, p.php && p.kind !== "static" ? ` · PHP ${p.php}` : ""),
        el(
          "div",
          { class: "row" },
          el("button", { class: "small", onclick: () => invoke("open_url", { url: p.url }).catch((e) => toast(String(e), true)) }, "Abrir site"),
          el("button", { class: "small", onclick: () => openPath(p.path) }, "Pasta"),
        ),
      ),
    ),
  );
}

function openPath(path) {
  invoke("open_path", { path }).catch((e) => toast(String(e), true));
}

async function refresh() {
  try {
    state = await invoke("snapshot");
  } catch (e) {
    toast(String(e), true);
    return;
  }
  renderWarnings();
  renderServices();
  renderProjects();
}

$("#btn-start").addEventListener("click", () => run("Serviços iniciados.", () => invoke("start_all")));
$("#btn-stop").addEventListener("click", () => run("Serviços parados.", () => invoke("stop_all")));
$("#btn-reload").addEventListener("click", () => run("Configurações regravadas.", () => invoke("reload")));
$("#link-root").addEventListener("click", (e) => {
  e.preventDefault();
  if (state) openPath(state.root);
});

$("#new-project").addEventListener("submit", (e) => {
  e.preventDefault();
  const name = $("#np-name").value.trim();
  const template = $("#np-template").value;
  const wait = template === "laravel" ? "Baixando o Laravel… isso pode levar alguns minutos." : null;
  if (wait) toast(wait);
  run(`Projeto ${name} criado.`, async () => {
    const errors = await invoke("create_project", { name, template });
    $("#np-name").value = "";
    return errors;
  });
});

refresh();
// Pega serviços que caíram sozinhos e pastas novas em www/.
setInterval(() => { if (!busy) refresh(); }, 3000);
