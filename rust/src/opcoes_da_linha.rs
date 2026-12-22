//! As opções da linha de comando dos programas: `--nome valor` ou só `--nome`.

pub struct Opcoes(Vec<String>);

impl Opcoes {
    pub fn da_linha() -> Self {
        Opcoes(std::env::args().skip(1).collect())
    }

    pub fn tem(&self, nome: &str) -> bool {
        self.0.iter().any(|a| a == nome)
    }

    pub fn valor(&self, nome: &str) -> Option<&str> {
        let k = self.0.iter().position(|a| a == nome)?;
        self.0.get(k + 1).map(String::as_str)
    }

    pub fn exige(&self, nome: &str) -> Result<&str, String> {
        self.valor(nome).ok_or(format!("falta {nome}"))
    }

    pub fn numero(&self, nome: &str, padrao: f64) -> Result<f64, String> {
        self.valor(nome).map_or(Ok(padrao), |x| x.parse().map_err(|_| format!("{nome} tem de ser um número: {x}")))
    }
}
