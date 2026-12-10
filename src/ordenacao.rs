//! Ordenação pelo cabeçalho das tabelas Produtos e Necessidades: um clique ordena
//! do menor para o maior (A–Z), o segundo do maior para o menor (Z–A) e o
//! terceiro volta à ordem normal da tabela.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direcao {
    Crescente,
    Decrescente,
}

impl Direcao {
    /// Seta mostrada no cabeçalho.
    pub fn seta(self) -> &'static str {
        match self {
            Self::Crescente => "▲",
            Self::Decrescente => "▼",
        }
    }
}

/// Coluna pela qual a tabela está ordenada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrdemColuna<C> {
    pub coluna: C,
    pub direcao: Direcao,
}

/// Ordenação depois de clicar no cabeçalho de `clicada`: outra coluna começa do menor
/// para o maior; a mesma coluna passa para maior → menor e, no terceiro clique, sai.
pub fn apos_clique<C: PartialEq>(atual: Option<OrdemColuna<C>>, clicada: C) -> Option<OrdemColuna<C>> {
    match atual {
        Some(o) if o.coluna == clicada => match o.direcao {
            Direcao::Crescente => Some(OrdemColuna { coluna: clicada, direcao: Direcao::Decrescente }),
            Direcao::Decrescente => None,
        },
        _ => Some(OrdemColuna { coluna: clicada, direcao: Direcao::Crescente }),
    }
}

/// Valor de uma célula para comparar.
#[derive(Debug, Clone, PartialEq)]
pub enum Chave {
    /// `None` = sem valor (célula com "—" que não é zero, ex.: divisão por zero).
    Numero(Option<f64>),
    Texto(String),
}

impl Chave {
    /// Texto comparado sem diferenciar maiúsculas nem acentos ("Água" junto de "agua").
    pub fn texto(s: &str) -> Self {
        Self::Texto(s.trim().chars().flat_map(char::to_lowercase).map(sem_acento).collect())
    }

    fn vazia(&self) -> bool {
        match self {
            Self::Numero(n) => n.is_none(),
            Self::Texto(s) => s.is_empty(),
        }
    }
}

fn sem_acento(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        outro => outro,
    }
}

/// Compara duas células na direção pedida. As vazias ficam sempre no fim, nas duas direções.
pub fn comparar(x: &Chave, y: &Chave, direcao: Direcao) -> Ordering {
    match (x.vazia(), y.vazia()) {
        (true, true) => return Ordering::Equal,
        (true, false) => return Ordering::Greater,
        (false, true) => return Ordering::Less,
        (false, false) => {}
    }
    let ordem = match (x, y) {
        (Chave::Numero(Some(a)), Chave::Numero(Some(b))) => a.total_cmp(b),
        (Chave::Texto(a), Chave::Texto(b)) => a.cmp(b),
        // Não acontece (a mesma coluna dá sempre o mesmo tipo); números antes de textos.
        (Chave::Numero(_), _) => Ordering::Less,
        (Chave::Texto(_), _) => Ordering::Greater,
    };
    match direcao {
        Direcao::Crescente => ordem,
        Direcao::Decrescente => ordem.reverse(),
    }
}

#[cfg(test)]
mod testes {
    use super::{Direcao::*, *};

    #[test]
    fn tres_cliques_na_mesma_coluna() {
        let um = apos_clique(None, "Cód.");
        assert_eq!(um, Some(OrdemColuna { coluna: "Cód.", direcao: Crescente }));
        let dois = apos_clique(um, "Cód.");
        assert_eq!(dois, Some(OrdemColuna { coluna: "Cód.", direcao: Decrescente }));
        assert_eq!(apos_clique(dois, "Cód."), None);
        // Outra coluna recomeça do menor para o maior.
        assert_eq!(apos_clique(dois, "Material"), Some(OrdemColuna { coluna: "Material", direcao: Crescente }));
    }

    #[test]
    fn numeros_textos_e_vazios() {
        let mut v = [Chave::Numero(Some(10.0)), Chave::Numero(None), Chave::Numero(Some(-2.0)), Chave::Numero(Some(3.5))];
        v.sort_by(|a, b| comparar(a, b, Crescente));
        assert_eq!(v, [Chave::Numero(Some(-2.0)), Chave::Numero(Some(3.5)), Chave::Numero(Some(10.0)), Chave::Numero(None)]);
        v.sort_by(|a, b| comparar(a, b, Decrescente));
        assert_eq!(v, [Chave::Numero(Some(10.0)), Chave::Numero(Some(3.5)), Chave::Numero(Some(-2.0)), Chave::Numero(None)]);

        let mut t: Vec<Chave> = ["Tampa", "", "água", "Álcool", "balde"].into_iter().map(Chave::texto).collect();
        t.sort_by(|a, b| comparar(a, b, Crescente));
        assert_eq!(t, ["agua", "alcool", "balde", "tampa", ""].map(|s| Chave::Texto(s.into())));
        t.sort_by(|a, b| comparar(a, b, Decrescente));
        assert_eq!(t[0], Chave::Texto("tampa".into()));
        assert_eq!(t[4], Chave::Texto(String::new()), "vazio continua no fim");
    }
}
