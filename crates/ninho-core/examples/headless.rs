//! Roda o Ninho sem interface: sobe tudo, mostra o estado e derruba ao
//! apertar Enter. Útil para testar o núcleo.
//!
//!     cargo run -p ninho-core --example headless -- [pasta-raiz]

use ninho_core::{Engine, Layout};

fn main() {
    let root = std::env::args()
        .nth(1)
        .map(Into::into)
        .unwrap_or_else(Layout::default_root);
    let mut engine = Engine::open(&root).expect("não consegui abrir a pasta do Ninho");

    for err in engine.start_all() {
        eprintln!("erro: {err}");
    }
    let snap = engine.snapshot();
    for w in &snap.warnings {
        eprintln!("aviso: {w}");
    }
    for s in &snap.services {
        println!("{:<14} {:<14} {:?}", s.label, s.version, s.status);
    }
    for p in &snap.projects {
        println!("{:<14} {:<26} PHP {}", p.name, p.url, p.php.as_deref().unwrap_or("-"));
    }

    println!("\nEnter para parar tudo.");
    let _ = std::io::stdin().read_line(&mut String::new());
    engine.stop_all();
}
