// Sem janela de console no Windows em release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod pty;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use ninho_core::git;
use ninho_core::project::{self, Template};
use ninho_core::{Engine, Layout, Snapshot};
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, RunEvent, State, WindowEvent};
use tauri::ipc::Channel;
use tauri_plugin_opener::OpenerExt;

use pty::{TermEvent, Terminals};

type Shared = Arc<Mutex<Engine>>;

/// Roda `f` com a Engine fora da thread da interface (iniciar serviços
/// espera os processos subirem; não queremos a janela travada).
async fn with_engine<T: Send + 'static>(
    state: &Shared,
    f: impl FnOnce(&mut Engine) -> T + Send + 'static,
) -> Result<T, String> {
    let shared = state.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut engine = shared.lock().unwrap_or_else(|p| p.into_inner());
        f(&mut engine)
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn snapshot(state: State<'_, Shared>) -> Result<Snapshot, String> {
    with_engine(&state, |e| e.snapshot()).await
}

#[tauri::command]
async fn start_all(state: State<'_, Shared>) -> Result<Vec<String>, String> {
    with_engine(&state, |e| e.start_all()).await
}

#[tauri::command]
async fn stop_all(state: State<'_, Shared>) -> Result<(), String> {
    with_engine(&state, |e| e.stop_all()).await
}

#[tauri::command]
async fn start_service(state: State<'_, Shared>, id: String) -> Result<(), String> {
    with_engine(&state, move |e| e.start(&id).map_err(|e| e.to_string())).await?
}

#[tauri::command]
async fn stop_service(state: State<'_, Shared>, id: String) -> Result<(), String> {
    with_engine(&state, move |e| e.stop(&id)).await
}

#[tauri::command]
async fn reload(state: State<'_, Shared>) -> Result<Vec<String>, String> {
    with_engine(&state, |e| e.reload()).await
}

#[tauri::command]
async fn create_project(
    state: State<'_, Shared>,
    name: String,
    template: Template,
) -> Result<Vec<String>, String> {
    // O Composer pode levar minutos: a trava só é usada antes e depois.
    let (www, php_dir) = with_engine(&state, |e| (e.layout.www(), e.default_php_dir())).await?;
    tauri::async_runtime::spawn_blocking(move || {
        project::scaffold(&www, &name, template, php_dir.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())?;
    with_engine(&state, |e| e.reload()).await
}

#[tauri::command]
async fn clone_project(
    state: State<'_, Shared>,
    url: String,
    name: String,
) -> Result<Vec<String>, String> {
    // O clone pode levar minutos: a trava só é usada antes e depois.
    let www = with_engine(&state, |e| e.layout.www()).await?;
    tauri::async_runtime::spawn_blocking(move || git::clone(&www, &url, &name))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    with_engine(&state, |e| e.reload()).await
}

/// Versão do Git instalado; `None` se não houver.
#[tauri::command]
async fn git_version() -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(git::version)
        .await
        .map_err(|e| e.to_string())
}

/// `version: None` volta o projeto para o PHP padrão.
#[tauri::command]
async fn set_project_php(
    state: State<'_, Shared>,
    name: String,
    version: Option<String>,
) -> Result<Vec<String>, String> {
    with_engine(&state, move |e| {
        e.set_project_php(&name, version.as_deref()).map_err(|e| e.to_string())
    })
    .await?
}

/// `version: None` volta o projeto para o Node padrão.
#[tauri::command]
async fn set_project_node(
    state: State<'_, Shared>,
    name: String,
    version: Option<String>,
) -> Result<(), String> {
    with_engine(&state, move |e| {
        e.set_project_node(&name, version.as_deref()).map_err(|e| e.to_string())
    })
    .await?
}

/// `port: None` tira a porta própria do projeto.
#[tauri::command]
async fn set_project_port(
    state: State<'_, Shared>,
    name: String,
    port: Option<u16>,
) -> Result<Vec<String>, String> {
    with_engine(&state, move |e| {
        e.set_project_port(&name, port).map_err(|e| e.to_string())
    })
    .await?
}

#[tauri::command]
async fn open_terminal(state: State<'_, Shared>, name: String) -> Result<(), String> {
    with_engine(&state, move |e| e.open_terminal(&name).map_err(|e| e.to_string())).await?
}

/// Terminal dentro da janela; `name` vazio abre na raiz do Ninho.
#[tauri::command]
async fn term_spawn(
    state: State<'_, Shared>,
    terminals: State<'_, Terminals>,
    name: Option<String>,
    cols: u16,
    rows: u16,
    on_event: Channel<TermEvent>,
) -> Result<u32, String> {
    let shell = with_engine(&state, move |e| e.shell(name.as_deref()).map_err(|e| e.to_string())).await??;
    terminals.spawn(&shell, cols, rows, on_event)
}

#[tauri::command]
fn term_write(terminals: State<'_, Terminals>, id: u32, data: String) -> Result<(), String> {
    terminals.write(id, &data)
}

#[tauri::command]
fn term_resize(terminals: State<'_, Terminals>, id: u32, cols: u16, rows: u16) -> Result<(), String> {
    terminals.resize(id, cols, rows)
}

/// Branch do Git na pasta do terminal; `None` fora de um repositório.
#[tauri::command]
fn term_branch(terminals: State<'_, Terminals>, id: u32) -> Option<String> {
    terminals.branch(id)
}

/// Branches do repositório da pasta do terminal, para o seletor.
#[tauri::command]
async fn term_branches(terminals: State<'_, Terminals>, id: u32) -> Result<git::Branches, String> {
    let cwd = terminals.cwd(id).ok_or("Terminal já fechado.")?;
    tauri::async_runtime::spawn_blocking(move || git::branches(&cwd).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

/// Troca de branch na pasta do terminal.
#[tauri::command]
async fn term_checkout(terminals: State<'_, Terminals>, id: u32, branch: String) -> Result<(), String> {
    let cwd = terminals.cwd(id).ok_or("Terminal já fechado.")?;
    tauri::async_runtime::spawn_blocking(move || git::checkout(&cwd, &branch).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn term_kill(terminals: State<'_, Terminals>, id: u32) {
    terminals.kill(id)
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<(), String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("Só abro endereços http(s).".into());
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

/// Abre pastas e arquivos, mas só dentro da raiz do Ninho.
#[tauri::command]
async fn open_path(app: AppHandle, state: State<'_, Shared>, path: String) -> Result<(), String> {
    let root = with_engine(&state, |e| e.layout.root.clone()).await?;
    let wanted = PathBuf::from(&path);
    let inside = match (wanted.canonicalize(), root.canonicalize()) {
        (Ok(w), Ok(r)) => w.starts_with(r),
        _ => false,
    };
    if !inside {
        return Err(format!("{path} está fora da pasta do Ninho."));
    }
    app.opener().open_path(path, None::<&str>).map_err(|e| e.to_string())
}

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItemBuilder::with_id("open", "Abrir o Ninho").build(app)?;
    let start = MenuItemBuilder::with_id("start", "Iniciar tudo").build(app)?;
    let stop = MenuItemBuilder::with_id("stop", "Parar tudo").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Sair").build(app)?;
    let menu = MenuBuilder::new(app)
        .items(&[&open, &start, &stop])
        .separator()
        .item(&quit)
        .build()?;

    let mut tray = TrayIconBuilder::with_id("ninho")
        .tooltip("Ninho")
        .menu(&menu)
        .on_menu_event(|app, event| {
            let shared = app.state::<Shared>().inner().clone();
            match event.id().as_ref() {
                "open" => show_main(app),
                "start" => {
                    std::thread::spawn(move || {
                        shared.lock().unwrap_or_else(|p| p.into_inner()).start_all();
                    });
                }
                "stop" => {
                    std::thread::spawn(move || {
                        shared.lock().unwrap_or_else(|p| p.into_inner()).stop_all();
                    });
                }
                "quit" => app.exit(0),
                _ => {}
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn main() {
    let root = Layout::default_root();
    let engine = Engine::open(&root).unwrap_or_else(|e| {
        panic!("Não consegui preparar a pasta do Ninho em {}: {e}", root.display())
    });
    let shared: Shared = Arc::new(Mutex::new(engine));

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(shared)
        .manage(Terminals::default())
        .setup(|app| {
            setup_tray(app)?;
            Ok(())
        })
        // Fechar a janela só esconde: os serviços continuam na bandeja.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            snapshot,
            start_all,
            stop_all,
            start_service,
            stop_service,
            reload,
            create_project,
            clone_project,
            git_version,
            set_project_php,
            set_project_node,
            set_project_port,
            open_terminal,
            term_spawn,
            term_write,
            term_resize,
            term_kill,
            term_branch,
            term_branches,
            term_checkout,
            open_url,
            open_path,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Ninho");

    app.run(|app, event| {
        if let RunEvent::Exit = event {
            // Ao sair, derruba tudo o que o Ninho subiu.
            let shared = app.state::<Shared>();
            shared.lock().unwrap_or_else(|p| p.into_inner()).stop_all();
            app.state::<Terminals>().kill_all();
        }
    });
}
