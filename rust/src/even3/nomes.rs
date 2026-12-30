//! O nome do evento no padrão dele: o que o organizador digitou torto, as maiúsculas e as siglas.

use super::texto::{Rx, regex, sem_acento};
use fancy_regex::Captures;
use std::collections::{HashMap, HashSet};

/// As palavras de ligação ficam minúsculas no meio do nome.
const LIGACAO: &str = "a à ao aos as às o os e ou que se com como da das de do dos em na nas no nos num numa um uma uns umas para \
    pela pelas pelo pelos por sem sob sobre entre até desde and at by for from in of on or the to with";
/// "IV COBPIT": o número da edição e uma palavra só, que não é uma destas, é a sigla do evento.
const COMUNS: &str = "AULA CICLO CONGRESSO CURSO ENCONTRO FEIRA FESTIVAL FORUM FÓRUM JORNADA MARATONA MOSTRA OFICINA PALESTRA \
    SEMANA SEMINARIO SEMINÁRIO SIMPOSIO SIMPÓSIO WORKSHOP";

fn esta(palavra: &str, lista: &str) -> bool {
    lista.split_whitespace().any(|p| p == palavra)
}

fn letras(t: &str) -> usize {
    t.chars().count()
}

fn maiuscula(t: &str) -> bool {
    t == t.to_uppercase()
}

fn minuscula(t: &str) -> bool {
    t == t.to_lowercase()
}

/// A primeira letra maiúscula e o resto minúsculo.
fn capitalizada(t: &str) -> String {
    let mut c = t.chars();
    c.next().map_or(String::new(), |p| p.to_uppercase().chain(c.as_str().to_lowercase().chars()).collect())
}

fn so_sigla(limpo: &str) -> bool {
    let ps: Vec<&str> = limpo.split(' ').filter(|p| regex!(r"\p{L}").is_match(p)).collect();
    ps.len() == 2
        && regex!(r"^X{0,3}(?:IX|IV|V?I{0,3})$").is_match(ps[0])
        && letras(ps[1]) <= 10
        && !esta(ps[1], COMUNS)
}

/// O nome no padrão do Alediov: travessão no lugar do hífen solto e maiúscula no começo de cada palavra, menos nas de
/// ligação. A mesma regra de `regras/src/nomes.rs` do app: mudou uma, mude a outra.
pub fn padronizar_nome(nome: &str) -> String {
    let limpo = nome.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut limpo = regex!(r" [-–](?= )").replace_all(&limpo, " —");
    if limpo.contains(' ') && maiuscula(&limpo) && !so_sigla(&limpo) {
        // em caixa alta ficam os números romanos e as siglas sem vogal (CRTR)
        let fica = regex!(r"^(?:[IVXLCDM]+|[^AEIOUÁÉÍÓÚÂÊÔÃÕ]{2,5})$");
        let palavra = |p: &str| if fica.is_match(p) { p.to_string() } else { p.to_lowercase() };
        limpo = limpo.split(' ').map(palavra).collect::<Vec<_>>().join(" ");
    }
    let mut comeco = true;
    regex!(r"[ /]+|[^ /]+").replace_all(&limpo, |c: &Captures| {
        let p = &c[0];
        if !regex!(r"\p{L}").is_match(p) {
            comeco = comeco || regex!(r"[—?!]|:$").is_match(p);
            return p.to_string();
        }
        let nua = regex!(r"^[\W_]+|[\W_]+$").replace_all(p, "");
        let primeira = comeco || p.starts_with(['"', '“', '(', '[']);
        comeco = regex!(r#"[:.?!]["”)]*$"#).is_match(p);
        if letras(&nua) > 1 && regex!(r"(?i)^(?!(?:VI|XI)$)X{0,3}(?:IX|IV|V?I{0,3})$").is_match(&nua) {
            p.to_uppercase() // "Xvi" é número romano; "Vi" e "Xi" também são palavras
        } else if !primeira && esta(&nua.to_lowercase(), LIGACAO) && (letras(&nua) > 1 || nua == "À" || minuscula(&nua))
        {
            if letras(&nua) > 1 && maiuscula(&nua) { p.into() } else { p.to_lowercase() } // "CRF TO" fica
        } else {
            regex!(r"^([\W_]*)(\p{L})").replace_all(p, |m: &Captures| format!("{}{}", &m[1], m[2].to_uppercase()))
        }
    })
}

/// O que o organizador digitou torto: "_" no lugar do travessão e dois-pontos colado na palavra seguinte.
pub fn arrumar_titulo(t: &str) -> String {
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut t = regex!(r" _+ ").replace_all(t.trim_matches([' ', '_']), " — ");
    if !maiuscula(&t) {
        // "Fronteiras E os Desafios", "Econômica, A Transição": a letra sozinha é ligação, menos em "Vitamina E" e parecidos
        t = regex!(
            r"(?i)(?<!vitamina)(?<!hepatite)(?<!classe)(?<!grupo)(?<!turma)(?<!tipo)(?<=\p{L}{4}) E(?= \p{L}+)(?! e\b)"
        )
        .replace_all(&t, " e");
        t = regex!(r"(?<=,) [AO](?= \p{L}{3,})|(?<= e) [AO](?= \p{L}{3,})")
            .replace_all(&t, |m: &Captures| m[0].to_lowercase());
    }
    // "Aula-Show" e "Mesa-redonda" são nomes: só o hífen colado depois destas vira ":"
    let colado = regex!(r"(?i)^((?:Palestra|Mini-?curso|Oficina|Workshop)(?: ao vivo)?) ?[-–](?=\p{L})");
    regex!(r"(?<=\p{L}):(?=\p{L})").replace_all(&colado.replace_all(&t, "$1:"), ": ")
}

/// Devolve às siglas a escrita do próprio evento: o Even3 passa o nome para "Iv Cobpit" e "No Aph", mas o resumo e a
/// programação (`apoio`) dizem COBPIT e APH. Só vale a palavra que lá está em caixa alta no meio de texto comum (um título
/// todo em maiúsculas não prova nada) e que a página nunca escreve em minúsculas, ou a mista (UniLogos).
pub fn siglas(nome: &str, apoio: &str, pagina: &str) -> String {
    let palavra = regex!(r"\p{L}+");
    let minusculas: HashSet<&str> = palavra.find_iter(pagina).map(|m| m.as_str()).filter(|p| minuscula(p)).collect();
    let palavras: Vec<&str> = palavra.find_iter(apoio).map(|m| m.as_str()).collect();
    let alta: Vec<bool> = palavras.iter().map(|p| maiuscula(p)).collect();
    let mut formas: HashMap<String, &str> = HashMap::new();
    for (i, &p) in palavras.iter().enumerate() {
        let sem_a_primeira: String = p.chars().skip(1).collect();
        let mista = !alta[i] && !minuscula(&sem_a_primeira);
        let em_volta = &alta[i.saturating_sub(2)..alta.len().min(i + 3)];
        let sozinha = alta[i] && em_volta.iter().filter(|a| **a).count() <= 2;
        let baixa = p.to_lowercase();
        let vale = mista || (sozinha && p == sem_acento(p) && !minusculas.contains(baixa.as_str()));
        if vale && (3..=10).contains(&letras(p)) && !esta(&baixa, LIGACAO) && (mista || !formas.contains_key(&baixa)) {
            formas.insert(baixa, p);
        }
    }
    let mut nome = nome.to_string();
    // o nome sem espaços: "Conteaunilogos2027" é o "CONTEA UNILOGOS 2027" do resumo
    if !nome.contains(' ') && letras(&nome) > 9 {
        let separada = nome.chars().map(|c| fancy_regex::escape(&c.to_string()).into_owned()).collect::<Vec<_>>();
        if let Some(m) = Rx::nova(&format!(r"(?i)\b{}\b", separada.join(r"\s?"))).find(apoio)
            && m.as_str().contains(' ')
        {
            nome = m.as_str().into();
        }
    }
    palavra.replace_all(&nome, |c: &Captures| {
        let p = &c[0];
        let comum = p == capitalizada(p) || maiuscula(p);
        formas.get(&p.to_lowercase()).filter(|_| comum).map_or(p, |f| f).to_string()
    })
}
