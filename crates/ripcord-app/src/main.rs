mod app;
mod backend;
mod pages;

use std::{path::PathBuf, process::ExitCode};

use app::{Page, RipcordApp};

fn usage() -> &'static str {
    "Uso: ripcord-app [--config <ripcord.toml>] [--page <overview|providers|models|credentials|control|voice|activity|memory|integrations|doctor|toml>]\n\nAbre o console desktop do Ripcord (GUI Rust/egui)."
}

fn parse_args() -> Result<(Option<PathBuf>, Page), String> {
    let mut config = None;
    let mut page = Page::Overview;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("{}", usage());
                std::process::exit(0);
            }
            "--version" | "-V" => {
                println!("ripcord-app {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            "--config" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--config exige um caminho".to_owned())?;
                config = Some(PathBuf::from(value));
            }
            "--page" => {
                let value = args
                    .next()
                    .ok_or_else(|| "--page exige um nome de página".to_owned())?;
                page = Page::from_arg(&value)
                    .ok_or_else(|| format!("Página desconhecida: {value}\n{}", usage()))?;
            }
            other if other.starts_with("--config=") => {
                config = Some(PathBuf::from(&other["--config=".len()..]));
            }
            other if other.starts_with("--page=") => {
                let value = &other["--page=".len()..];
                page = Page::from_arg(value)
                    .ok_or_else(|| format!("Página desconhecida: {value}\n{}", usage()))?;
            }
            other => return Err(format!("Argumento desconhecido: {other}\n{}", usage())),
        }
    }
    Ok((config, page))
}

fn main() -> ExitCode {
    let (config_arg, initial_page) = match parse_args() {
        Ok(parsed) => parsed,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    let config_path = match &config_arg {
        Some(path) => match std::path::absolute(path) {
            Ok(path) => path,
            Err(error) => {
                eprintln!("Caminho de configuração inválido: {error}");
                return ExitCode::from(2);
            }
        },
        None => backend::default_config_path(),
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1220.0, 800.0])
            .with_min_inner_size([940.0, 620.0])
            .with_title("Ripcord"),
        ..Default::default()
    };
    let result = eframe::run_native(
        "Ripcord",
        options,
        Box::new(move |cc| {
            Ok(Box::new(RipcordApp::new(
                cc,
                config_path,
                config_arg,
                initial_page,
            )))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Falha ao abrir a interface Ripcord: {error}");
            ExitCode::from(1)
        }
    }
}
