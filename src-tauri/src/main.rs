// Evita janela de console extra (relevante apenas fora do Linux).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

const HELP: &str = "IronFormat — Converta sem limites.

Uso:
  ironformat [ARQUIVOS...]        Abre a interface (opcionalmente com arquivos)
  ironformat --diagnose [--json]  Verifica ferramentas e capacidades sem interface
  ironformat --version            Mostra a versão
  ironformat --help               Mostra esta ajuda

Códigos de saída de --diagnose: 0 = pronto; 3 = ferramentas essenciais ausentes.
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{HELP}");
        return;
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("ironformat {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--diagnose") {
        std::process::exit(ironformat_lib::diagnose(args.iter().any(|a| a == "--json")));
    }
    if unsafe { libc::geteuid() } == 0 && std::env::var_os("IRONFORMAT_ALLOW_ROOT").is_none() {
        eprintln!("IronFormat não deve ser executado como root. Abra-o com seu usuário normal.");
        std::process::exit(1);
    }
    // Arquivos recebidos do menu "Abrir com" / linha de comando: somente caminhos locais existentes.
    let files: Vec<String> = args
        .into_iter()
        .filter(|a| !a.starts_with('-'))
        .filter_map(|a| {
            let p = a
                .strip_prefix("file://")
                .map(|s| s.to_string())
                .unwrap_or(a);
            std::fs::canonicalize(&p)
                .ok()
                .map(|c| c.to_string_lossy().to_string())
        })
        .take(1000)
        .collect();
    ironformat_lib::run(files);
}
