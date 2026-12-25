//! Repete rodadas gravadas (as fitas de `ouro`) e compara tudo com o que está nelas: a saída, o estado, o log, os
//! pedidos e o relógio. Os testes já fazem isso; aqui saem as diferenças uma a uma.
//!
//! Uso: conferir [--aceitar] <fita.json.gz>…   (sai com 1 se alguma rodada for diferente)
//!
//! Mudou uma regra de propósito? Com `--aceitar`, a fita passa a guardar o resultado de agora: ver no texto que saiu se
//! só mudou o que era para mudar.

use orbita_testes::fita;
use std::error::Error;
use std::time::Instant;

fn main() -> Result<(), Box<dyn Error>> {
    let (opcoes, fitas): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|a| a.starts_with("--"));
    let aceitar = match &opcoes[..] {
        [] => false,
        [o] if o == "--aceitar" => true,
        _ => return Err("uso: conferir [--aceitar] <fita.json.gz>…".into()),
    };
    let mut diferentes = 0;
    for nome in &fitas {
        let t = Instant::now();
        let feita = fita::repetir_qualquer(nome).map_err(|e| format!("{nome}: {e}"))?;
        let d = &feita.diferencas;
        let quando = if d.total == 0 { "IGUAL" } else { "DIFERENTE" };
        let ms = t.elapsed().as_millis();
        let (iguais, quase, total) = (d.iguais, d.quase, d.total);
        println!("{quando} {nome}: {iguais} campos iguais, {quase} no arredondamento, {total} diferentes ({ms} ms)");
        d.linhas.iter().for_each(|l| println!("  {l}"));
        if total > 0 && aceitar {
            feita.aceitar(nome).map_err(|e| format!("{nome}: {e}"))?;
            println!("  aceita");
        } else if total > 0 {
            diferentes += 1;
        }
    }
    if diferentes > 0 {
        return Err(format!("{diferentes} diferente(s)").into());
    }
    Ok(())
}
