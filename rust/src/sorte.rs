//! O gerador de números aleatórios do Python (`random.Random`: Mersenne Twister e os mesmos sorteios em cima dele).
//! A Evolução guarda só a semente: com outro gerador, as versões que nascem seriam outras.

use sha2::{Digest, Sha512};

const N: usize = 624;

pub struct Sorte {
    mt: [u32; N],
    i: usize,
    gauss: Option<f64>,
}

impl Sorte {
    /// `random.Random(semente)` para um inteiro não negativo.
    pub fn nova(semente: u64) -> Self {
        let mut chave = vec![semente as u32];
        if semente >> 32 != 0 {
            chave.push((semente >> 32) as u32);
        }
        Self::da_chave(&chave)
    }

    /// `random.Random("texto")`: os bytes do texto e o SHA-512 dele viram um inteiro.
    pub fn de_texto(texto: &str) -> Self {
        let mut bytes = texto.as_bytes().to_vec();
        bytes.extend(Sha512::digest(texto.as_bytes()));
        let palavra = |b: &[u8]| b.iter().fold(0, |x, y| (x << 8) | u32::from(*y));
        Self::da_chave(&bytes.rchunks(4).map(palavra).collect::<Vec<_>>())
    }

    /// Da palavra menos significativa para a mais.
    fn da_chave(chave: &[u32]) -> Self {
        let mut mt = [0u32; N];
        mt[0] = 19_650_218;
        for k in 1..N {
            mt[k] = 1_812_433_253u32.wrapping_mul(mt[k - 1] ^ (mt[k - 1] >> 30)).wrapping_add(k as u32);
        }
        let (mut i, mut j) = (1, 0);
        for _ in 0..N.max(chave.len()) {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1_664_525))
                .wrapping_add(chave[j])
                .wrapping_add(j as u32);
            i += 1;
            j += 1;
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
            }
            if j >= chave.len() {
                j = 0;
            }
        }
        for _ in 0..N - 1 {
            mt[i] = (mt[i] ^ (mt[i - 1] ^ (mt[i - 1] >> 30)).wrapping_mul(1_566_083_941)).wrapping_sub(i as u32);
            i += 1;
            if i >= N {
                mt[0] = mt[N - 1];
                i = 1;
            }
        }
        mt[0] = 0x8000_0000;
        Sorte { mt, i: N, gauss: None }
    }

    fn u32(&mut self) -> u32 {
        if self.i >= N {
            for k in 0..N {
                let y = (self.mt[k] & 0x8000_0000) | (self.mt[(k + 1) % N] & 0x7fff_ffff);
                self.mt[k] = self.mt[(k + 397) % N] ^ (y >> 1) ^ if y & 1 == 1 { 0x9908_b0df } else { 0 };
            }
            self.i = 0;
        }
        let mut y = self.mt[self.i];
        self.i += 1;
        y ^= y >> 11;
        y ^= (y << 7) & 0x9d2c_5680;
        y ^= (y << 15) & 0xefc6_0000;
        y ^ (y >> 18)
    }

    /// `random()`: [0, 1)
    pub fn real(&mut self) -> f64 {
        let (a, b) = (self.u32() >> 5, self.u32() >> 6);
        (f64::from(a) * 67_108_864.0 + f64::from(b)) / 9_007_199_254_740_992.0
    }

    /// `randrange(n)`, para n até 2³¹
    pub fn abaixo(&mut self, n: usize) -> usize {
        assert!(n > 0 && n < 1 << 32, "sorteio sem opções");
        let bits = usize::BITS - n.leading_zeros();
        loop {
            let r = (self.u32() >> (32 - bits)) as usize;
            if r < n {
                return r;
            }
        }
    }

    pub fn escolher<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.abaixo(xs.len())]
    }

    pub fn entre(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.real()
    }

    /// `gauss(0, sigma)`
    pub fn normal(&mut self, sigma: f64) -> f64 {
        let z = self.gauss.take().unwrap_or_else(|| {
            let ang = self.real() * std::f64::consts::TAU;
            let raio = (-2.0 * (1.0 - self.real()).ln()).sqrt();
            self.gauss = Some(ang.sin() * raio);
            ang.cos() * raio
        });
        0.0 + z * sigma
    }

    /// `shuffle(xs)`
    pub fn embaralhar<T>(&mut self, xs: &mut [T]) {
        for i in (1..xs.len()).rev() {
            let j = self.abaixo(i + 1);
            xs.swap(i, j);
        }
    }

    /// `sample(xs, k)`: `k` diferentes, na ordem do sorteio.
    pub fn amostra<T: Clone>(&mut self, xs: &[T], k: usize) -> Vec<T> {
        let n = xs.len();
        assert!(k <= n, "amostra maior que a lista");
        let mut limite = 21;
        if k > 5 {
            limite += 4usize.pow(((k as f64 * 3.0).ln() / 4f64.ln()).ceil() as u32);
        }
        if n <= limite {
            let mut poca = xs.to_vec();
            return (0..k)
                .map(|i| {
                    let j = self.abaixo(n - i);
                    let x = poca[j].clone();
                    poca[j] = poca[n - i - 1].clone();
                    x
                })
                .collect();
        }
        let mut ja = std::collections::HashSet::new();
        (0..k)
            .map(|_| {
                loop {
                    let j = self.abaixo(n);
                    if ja.insert(j) {
                        break xs[j].clone();
                    }
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    /// `random.Random("2026-11-20").shuffle(range(12))`
    #[test]
    fn embaralha_como_o_python() {
        let mut l: Vec<i32> = (0..12).collect();
        Sorte::de_texto("2026-11-20").embaralhar(&mut l);
        assert_eq!(l, [3, 6, 5, 8, 0, 9, 1, 11, 10, 4, 2, 7]);
    }

    /// Números tirados do Python 3.13 (`random.Random(…)`).
    #[test]
    fn igual_ao_python() {
        let mut r = Sorte::nova(12_345_678_901_234);
        let (xs, ys): (Vec<i32>, Vec<i32>) = ((0..40).collect(), (0..10).collect());
        assert_eq!((r.real(), r.real()), (0.02504137575317178, 0.14532691110186335));
        assert_eq!(
            (r.normal(2.0), r.normal(2.0), r.normal(0.5)),
            (-1.8231311194305746, 0.9117140196241221, -0.26265919557776224)
        );
        assert_eq!((r.abaixo(1 << 30), r.abaixo(7), *r.escolher(&xs)), (423314088, 1, 23));
        assert_eq!(r.amostra(&xs, 3), [14, 23, 22]);
        assert_eq!(r.amostra(&ys, 3), [7, 4, 1]);
        assert_eq!(r.amostra(&xs, 8), [10, 11, 24, 29, 37, 34, 6, 9]);
        assert_eq!(r.entre(-1.0, 3.0), 2.428667143283796);
        assert_eq!(Sorte::nova(0).real(), 0.8444218515250481);
        let mut r = Sorte::de_texto("robos.grade.1797900600000");
        assert_eq!((r.real(), r.real()), (0.5423004228058096, 0.5011156288696949));
    }
}
