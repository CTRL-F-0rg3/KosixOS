use std::io::{self, Read, Write};
use std::process::ExitCode;

const USAGE: &str = "użycie: kosix-fetch ADRES [-o PLIK]\npobiera zasób HTTP/HTTPS na standardowe wyjście albo do pliku";
const USER_AGENT: &str = concat!("kosix-fetch/", env!("CARGO_PKG_VERSION"), " (KosixOS)");

const EXIT_NETWORK: u8 = 1;
const EXIT_HTTP: u8 = 3;

fn fetch(url: &str) -> Result<Vec<u8>, (u8, String)> {
    let response = ureq::get(url).set("User-Agent", USER_AGENT).call().map_err(|e| match e {
        ureq::Error::Status(code, _) => (EXIT_HTTP, format!("serwer odpowiedział HTTP {code}")),
        other => (EXIT_NETWORK, other.to_string()),
    })?;
    let mut body = Vec::new();
    response.into_reader().read_to_end(&mut body).map_err(|e| (EXIT_NETWORK, e.to_string()))?;
    Ok(body)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(url) = args.iter().find(|a| !a.starts_with('-')).filter(|_| !args.iter().any(|a| a == "-h" || a == "--help")) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let output = args.iter().position(|a| a == "-o").and_then(|i| args.get(i + 1));
    let body = match fetch(url) {
        Ok(body) => body,
        Err((code, e)) => {
            eprintln!("kosix-fetch: {url}: {e}");
            return ExitCode::from(code);
        }
    };
    let written = match output {
        Some(path) => std::fs::write(path, &body),
        None => io::stdout().write_all(&body),
    };
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("kosix-fetch: zapis: {e}");
            ExitCode::FAILURE
        }
    }
}
