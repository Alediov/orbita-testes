//! Dias e semanas no horário de Brasília (sem horário de verão desde 2019). Os instantes são ms desde 1970 (UTC).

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

/// "21/12 às 09h"
pub fn quando_br(ms: i64) -> String {
    let (_, m, d) = civil(dia_num(ms));
    format!("{d:02}/{m:02} às {:02}h", (ms + FUSO).rem_euclid(DIA) / HORA)
}

#[cfg(test)]
mod testes {
    use super::*;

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
