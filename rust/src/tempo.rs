//! Dias e semanas no horário de Brasília (sem horário de verão desde 2019). Os instantes são ms desde 1970 (UTC).

pub const MINUTO: i64 = 60_000;
pub const HORA: i64 = 3_600_000;
pub const DIA: i64 = 86_400_000;
pub const FUSO: i64 = -3 * HORA;

/// Dia do calendário como número de dias desde 01/01/1970.
pub type Dia = i64;

/// (ano, mês, dia) de um número de dias (algoritmo civil de Howard Hinnant).
fn civil(d: Dia) -> (i64, i64, i64) {
    let z = d + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(mes <= 2), mes, doy - (153 * mp + 2) / 5 + 1)
}

fn de_civil(ano: i64, mes: i64, dia: i64) -> Dia {
    let y = ano - i64::from(mes <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if mes > 2 { mes - 3 } else { mes + 9 }) + 2) / 5 + dia - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

/// "AAAA-MM-DD"
pub fn iso(d: Dia) -> String {
    let (a, m, d) = civil(d);
    format!("{a:04}-{m:02}-{d:02}")
}

pub fn de_iso(s: &str) -> Option<Dia> {
    let mut p = s.splitn(3, '-').map(|x| x.parse::<i64>().ok());
    let (a, m, d) = (p.next()??, p.next()??, p.next()??);
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| de_civil(a, m, d))
}

/// O número do dia de um "AAAA-MM-DD" que nós mesmos escrevemos.
pub fn ordinal(s: &str) -> Dia {
    de_iso(s).unwrap_or_else(|| panic!("data inválida no estado: {s:?}"))
}

pub fn dia_num(ms: i64) -> Dia {
    (ms + FUSO).div_euclid(DIA)
}

pub fn dia_de(ms: i64) -> String {
    iso(dia_num(ms))
}

/// Meia-noite de Brasília do dia, em ms.
pub fn ms_do_dia(d: Dia) -> i64 {
    d * DIA - FUSO
}

/// 0 = segunda … 6 = domingo
pub fn dia_da_semana(d: Dia) -> i64 {
    (d + 3).rem_euclid(7)
}

pub fn segunda_feira(d: Dia) -> Dia {
    d - dia_da_semana(d)
}

/// O número da semana (de segunda a domingo).
pub fn semana_num(d: Dia) -> i64 {
    (d + 3).div_euclid(7)
}

pub fn segunda_da_semana(w: i64) -> Dia {
    w * 7 - 3
}

/// O dia que o relógio marca em UTC.
pub fn dia_utc(ms: i64) -> Dia {
    ms.div_euclid(DIA)
}

/// (ano, mês, dia)
pub fn ano_mes_dia(d: Dia) -> (i64, i64, i64) {
    civil(d)
}

/// O dia, se ele existe no calendário.
pub fn dia_valido(ano: i64, mes: i64, dia: i64) -> Option<Dia> {
    if !(1..=9999).contains(&ano) || !(1..=12).contains(&mes) {
        return None;
    }
    let d = de_civil(ano, mes, dia);
    (civil(d) == (ano, mes, dia)).then_some(d)
}

/// "AAAA-MM-DDTHH:MM:SSZ"
pub fn iso_utc(ms: i64) -> String {
    let s = ms.rem_euclid(DIA) / 1000;
    format!("{}T{:02}:{:02}:{:02}Z", iso(dia_utc(ms)), s / 3600, s / 60 % 60, s % 60)
}

/// O instante (ms) de uma data ISO 8601 com ou sem hora, fração e fuso (sem fuso: UTC).
pub fn instante_iso(s: &str) -> Option<i64> {
    let numero = |x: &str| x.bytes().all(|b| b.is_ascii_digit()).then(|| x.parse::<i64>().ok()).flatten();
    let par = |x: &str| (x.len() == 2).then(|| numero(x)).flatten();
    let data = s.get(..10)?;
    let (b, mut campos) = (data.as_bytes(), data.split('-'));
    if b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let d = dia_valido(numero(campos.next()?)?, numero(campos.next()?)?, numero(campos.next()?)?)?;
    let resto = &s[10..];
    if resto.is_empty() {
        return Some(d * DIA);
    }
    let resto = resto.strip_prefix(['T', 't', ' '])?;
    let (hora, fuso) = match resto.find(['Z', 'z', '+', '-']) {
        Some(k) => resto.split_at(k),
        None => (resto, "Z"),
    };
    let segundos_de = |x: &str| {
        let partes: Vec<i64> = if x.contains(':') {
            x.split(':').map(par).collect::<Option<_>>()?
        } else {
            x.as_bytes().chunks(2).map(|c| par(std::str::from_utf8(c).ok()?)).collect::<Option<_>>()?
        };
        let (h, m, s) = match partes[..] {
            [h] => (h, 0, 0),
            [h, m] => (h, m, 0),
            [h, m, s] => (h, m, s),
            _ => return None,
        };
        (h < 24 && m < 60 && s < 60).then_some(h * 3600 + m * 60 + s)
    };
    let (inteira, fracao) = hora.split_once(['.', ',']).unwrap_or((hora, "0"));
    let micros = numero(&format!("{:0<6.6}", fracao))?;
    let desvio = match fuso {
        "Z" | "z" => 0,
        _ => segundos_de(&fuso[1..])? * if fuso.starts_with('-') { -1 } else { 1 },
    };
    let total = (d * 86_400 + segundos_de(inteira)? - desvio) * 1_000_000 + micros;
    Some((total as f64 / 1e6 * 1000.0) as i64)
}

/// "21/12"
pub fn dia_mes(ms: i64) -> String {
    let (_, m, d) = civil(dia_num(ms));
    format!("{d:02}/{m:02}")
}

/// "21/12 às 09h"
pub fn quando_br(ms: i64) -> String {
    let (_, m, d) = civil(dia_num(ms));
    format!("{d:02}/{m:02} às {:02}h", (ms + FUSO).rem_euclid(DIA) / HORA)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn instantes_iso() {
        let base = 1_795_370_400_000; // 22/11/2026, 18h UTC
        for s in [
            "2026-11-22T18:00:00Z",
            "2026-11-22T18:00Z",
            "2026-11-22T15:00-03:00",
            "2026-11-22 18:00:00+00:00",
            "2026-11-22T18",
            "2026-11-22T18:00:00.0000001Z",
        ] {
            assert_eq!(instante_iso(s), Some(base), "{s}");
        }
        assert_eq!(instante_iso("2026-11-22T18:00:00.123456789Z"), Some(base + 123));
        assert_eq!(instante_iso("2026-11-22"), Some(base - 18 * HORA));
        for s in ["", "ontem", "2026-13-01", "2026-02-30T10:00Z", "2026-11-22T25:00Z", "2026-11-22T1:00Z"] {
            assert_eq!(instante_iso(s), None, "{s}");
        }
        assert_eq!((iso_utc(base), dia_mes(base)), ("2026-11-22T18:00:00Z".into(), "22/11".into()));
    }

    #[test]
    fn dias() {
        for d in -1000..40_000 {
            assert_eq!(de_iso(&iso(d)), Some(d));
        }
        assert_eq!(iso(0), "1970-01-01");
        assert_eq!(iso(ordinal("2028-02-28") + 1), "2028-02-29");
        let ms = 1_797_900_622_054;
        assert_eq!((dia_de(ms), quando_br(ms)), ("2026-12-21".into(), "21/12 às 21h".into()));
        assert_eq!(dia_num(ms_do_dia(20_000)), 20_000);
        assert_eq!(dia_num(ms_do_dia(20_000) - 1), 19_999);
        assert_eq!(dia_da_semana(ordinal("2026-12-21")), 0);
        assert_eq!(segunda_da_semana(semana_num(ordinal("2026-12-27"))), ordinal("2026-12-21"));
        assert_eq!((de_iso("lixo"), de_iso("2026-13-01")), (None, None));
    }
}
