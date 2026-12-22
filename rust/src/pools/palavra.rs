//! Os inteiros de 256 bits que os contratos devolvem, convertidos com um arredondamento só (como o Python faz).

/// Uma palavra de 32 bytes: a metade de cima e a de baixo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Palavra {
    alto: u128,
    baixo: u128,
}

impl Palavra {
    /// Até 64 algarismos, sem o "0x"; vazio vale 0.
    pub fn de_hex(x: &str) -> Option<Self> {
        let metade = |s: &str| if s.is_empty() { Some(0) } else { u128::from_str_radix(s, 16).ok() };
        if x.len() > 64 {
            return None;
        }
        let corte = x.len().saturating_sub(32);
        Some(Palavra { alto: metade(x.get(..corte)?)?, baixo: metade(x.get(corte..)?)? })
    }

    pub fn em_f64(self) -> f64 {
        if self.alto == 0 {
            return self.baixo as f64;
        }
        let n = self.alto.leading_zeros();
        let (cima, resto) =
            if n == 0 { (self.alto, self.baixo) } else { (self.alto << n | self.baixo >> (128 - n), self.baixo << n) };
        // o bit de baixo guarda se havia mais alguma coisa: decide os empates do arredondamento
        (cima | u128::from(resto != 0)) as f64 * 2f64.powi(128 - n as i32)
    }

    /// O valor sem o sinal, lida como um inteiro com sinal.
    pub fn modulo(self) -> u128 {
        if self.alto >> 127 == 1 { self.baixo.wrapping_neg() } else { self.baixo }
    }

    /// Um número que cabe em 64 bits (com sinal).
    pub fn pequeno(self) -> i64 {
        self.baixo as i64
    }

    pub fn u128(self) -> u128 {
        self.baixo
    }
}

/// `a / b` com um arredondamento só.
pub fn razao(a: u128, b: u128) -> f64 {
    if a == 0 || b == 0 {
        return 0.0;
    }
    let (mut q, mut r, mut casas) = (a / b, a % b, 0);
    while q < 1 << 66 {
        let falta = b - r;
        let bit = r >= falta;
        r = if bit { r - falta } else { r + r };
        q = q << 1 | u128::from(bit);
        casas += 1;
    }
    (q | u128::from(r != 0)) as f64 * 2f64.powi(-casas)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn um_arredondamento_so() {
        let p = |s: &str| Palavra::de_hex(s).unwrap();
        assert_eq!(p("ff").em_f64(), 255.0);
        assert_eq!(p(&format!("1{}", "0".repeat(40))).em_f64(), 2f64.powi(160));
        assert_eq!(p(&"f".repeat(64)).modulo(), 1);
        assert_eq!(p(&format!("{}18", "f".repeat(62))).pequeno(), -232);
        assert_eq!(Palavra::de_hex(""), Some(Palavra::default()));
        assert_eq!(Palavra::de_hex("xyz"), None);
        // os mesmos números do Python: a / b com inteiros grandes
        assert_eq!(razao(123_456_789_012_345_678_901_234, 10u128.pow(18)), 123_456.789_012_345_68);
        assert_eq!(razao(1, 3), 1.0 / 3.0);
        assert_eq!(razao(2_500_000_001, 1_000_000), 2500.000001);
        assert_eq!((razao(0, 7), razao(7, 0), razao(6, 3)), (0.0, 0.0, 2.0));
    }
}
