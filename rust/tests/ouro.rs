//! As rodadas de `ouro`: gravadas com o código antigo, em Python, na última vez em que os dois deram o mesmo
//! resultado (25/12/2026). Repetidas aqui, sem rede, têm de dar o que está nelas, até a última casa.
//! Mudou uma regra de propósito? `conferir --aceitar` (rust/src/bin/conferir.rs).

use orbita_testes::fita;
use std::path::{Path, PathBuf};

fn fitas(pasta: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for x in std::fs::read_dir(pasta).expect("ouro") {
        let p = x.expect("ouro").path();
        if p.is_dir() { out.extend(fitas(&p)) } else { out.push(p) }
    }
    out.sort();
    out
}

fn conferir(pasta: &str) {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ouro").join(pasta);
    let fitas = fitas(&raiz);
    assert!(!fitas.is_empty(), "{pasta} sem fitas");
    let mut erros = vec![];
    for f in fitas {
        let nome = f.to_string_lossy();
        match fita::repetir_qualquer(&nome) {
            Ok(r) if r.diferencas.total == 0 => {}
            Ok(r) => erros.push(format!("{nome}\n  {}", r.diferencas.linhas.join("\n  "))),
            Err(e) => erros.push(format!("{nome}: {e}")),
        }
    }
    assert!(erros.is_empty(), "{}", erros.join("\n"));
}

macro_rules! ouro {
    ($($pasta:ident)*) => { $(#[test] fn $pasta() { conferir(stringify!($pasta)) })* };
}

ouro! { cofres funding robos looping opcoes pools apostas intervalo previsao memes evolucao mercado ideias }
