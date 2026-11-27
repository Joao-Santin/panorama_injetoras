//! Fórmulas das colunas personalizadas: contas entre as colunas numéricas de
//! uma tabela, ex.: `Estoque − Vendas` ou `(Estoque + Produzido Parcial) × 2`.
//!
//! A fórmula é guardada já separada em termos (coluna, número, operador,
//! parênteses), montada clicando nos botões do editor. Assim ela continua
//! valendo mesmo que o nome de uma coluna mude.

use serde::{Deserialize, Serialize};

use crate::{colunas::Coluna, fmt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operador {
    Soma,
    Subtracao,
    Multiplicacao,
    Divisao,
}

impl Operador {
    pub const TODOS: [Self; 4] = [Self::Soma, Self::Subtracao, Self::Multiplicacao, Self::Divisao];

    pub fn simbolo(self) -> &'static str {
        match self {
            Self::Soma => "+",
            Self::Subtracao => "−",
            Self::Multiplicacao => "×",
            Self::Divisao => "÷",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(bound = "C: Coluna")]
pub enum Termo<C> {
    Coluna(C),
    Numero(f64),
    Operador(Operador),
    AbreParentese,
    FechaParentese,
}

/// Como o resultado aparece na tabela.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Formato {
    /// Como as quantidades: inteiro se for redondo, senão 3 casas.
    #[default]
    Quantidade,
    /// Sempre 2 casas.
    Decimal,
    Moeda,
}

impl Formato {
    pub const TODOS: [Self; 3] = [Self::Quantidade, Self::Decimal, Self::Moeda];

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Quantidade => "Quantidade",
            Self::Decimal => "Decimal (2 casas)",
            Self::Moeda => "Moeda (R$)",
        }
    }

    pub fn formatar(self, v: f64) -> String {
        match self {
            Self::Quantidade => fmt::qtd(v),
            Self::Decimal => fmt::num(v, 2),
            Self::Moeda => fmt::moeda(v),
        }
    }
}

impl std::fmt::Display for Formato {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.rotulo())
    }
}

/// Fórmula escrita para mostrar ao usuário, ex.: "Estoque − Vendas".
pub fn texto<C: Coluna>(termos: &[Termo<C>]) -> String {
    let mut s = String::new();
    for t in termos {
        let parte = match t {
            Termo::Coluna(c) => c.rotulo().to_string(),
            Termo::Numero(n) => numero(*n),
            Termo::Operador(o) => o.simbolo().to_string(),
            Termo::AbreParentese => "(".into(),
            Termo::FechaParentese => ")".into(),
        };
        // Sem espaço por dentro dos parênteses: "(Estoque − Vendas) × 2".
        let cola = matches!(t, Termo::FechaParentese) || s.ends_with('(');
        if !s.is_empty() && !cola {
            s.push(' ');
        }
        s.push_str(&parte);
    }
    s
}

/// Número da fórmula sem zeros sobrando: "20", "1,5", "0,125".
fn numero(n: f64) -> String {
    if n.fract() == 0.0 {
        return fmt::num(n, 0);
    }
    fmt::num(n, 6).trim_end_matches('0').to_string()
}

/// Confere se a fórmula está completa; `Err` diz o que falta, para mostrar no editor.
pub fn validar<C: Coluna>(termos: &[Termo<C>]) -> Result<(), String> {
    if termos.is_empty() {
        return Err("Monte a fórmula com as colunas e as operações.".into());
    }
    if !termos.iter().any(|t| matches!(t, Termo::Coluna(_))) {
        return Err("Use pelo menos uma coluna na fórmula.".into());
    }
    let mut p = Leitor { termos, pos: 0, valor: |_: C| Some(0.0) };
    p.expressao().map_err(|e| e.to_string())?;
    match termos.get(p.pos) {
        None => Ok(()),
        Some(Termo::FechaParentese) => Err("Há um \")\" sem o \"(\" correspondente.".into()),
        Some(_) => Err("Falta uma operação entre dois valores.".into()),
    }
}

/// Resultado da fórmula para uma linha; `valor` dá o número de cada coluna.
/// `None` = fórmula incompleta, divisão por zero ou coluna sem valor.
pub fn avaliar<C: Coluna>(termos: &[Termo<C>], valor: impl Fn(C) -> Option<f64>) -> Option<f64> {
    let mut p = Leitor { termos, pos: 0, valor };
    let v = p.expressao().ok()??;
    (p.pos == termos.len() && v.is_finite()).then_some(v)
}

#[derive(Debug)]
enum Erro {
    Incompleta,
    FaltaFechar,
    Inesperado,
}

impl std::fmt::Display for Erro {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Incompleta => "A fórmula termina numa operação: falta um valor depois dela.",
            Self::FaltaFechar => "Falta fechar um parêntese.",
            Self::Inesperado => "Falta um valor antes da operação.",
        })
    }
}

/// Leitura com a precedência usual: × e ÷ antes de + e −; o − na frente de um valor o torna negativo.
/// O resultado interno é `Option` porque uma divisão por zero não é erro da fórmula, só da linha.
struct Leitor<'t, C, F> {
    termos: &'t [Termo<C>],
    pos: usize,
    valor: F,
}

impl<C: Coluna, F: Fn(C) -> Option<f64>> Leitor<'_, C, F> {
    fn proximo(&self) -> Option<&Termo<C>> {
        self.termos.get(self.pos)
    }

    fn operador(&self, aceitos: [Operador; 2]) -> Option<Operador> {
        match self.proximo() {
            Some(Termo::Operador(o)) if aceitos.contains(o) => Some(*o),
            _ => None,
        }
    }

    fn expressao(&mut self) -> Result<Option<f64>, Erro> {
        let mut v = self.produto()?;
        while let Some(o) = self.operador([Operador::Soma, Operador::Subtracao]) {
            self.pos += 1;
            let d = self.produto()?;
            v = v.zip(d).map(|(a, b)| if o == Operador::Soma { a + b } else { a - b });
        }
        Ok(v)
    }

    fn produto(&mut self) -> Result<Option<f64>, Erro> {
        let mut v = self.fator()?;
        while let Some(o) = self.operador([Operador::Multiplicacao, Operador::Divisao]) {
            self.pos += 1;
            let d = self.fator()?;
            v = match (v, d, o) {
                (Some(a), Some(b), Operador::Multiplicacao) => Some(a * b),
                (Some(a), Some(b), _) if b != 0.0 => Some(a / b),
                _ => None,
            };
        }
        Ok(v)
    }

    fn fator(&mut self) -> Result<Option<f64>, Erro> {
        let t = *self.proximo().ok_or(Erro::Incompleta)?;
        self.pos += 1;
        match t {
            Termo::Coluna(c) => Ok((self.valor)(c)),
            Termo::Numero(n) => Ok(Some(n)),
            Termo::Operador(Operador::Subtracao) => Ok(self.fator()?.map(|v| -v)),
            Termo::Operador(_) | Termo::FechaParentese => Err(Erro::Inesperado),
            Termo::AbreParentese => {
                let v = self.expressao()?;
                match self.proximo() {
                    Some(Termo::FechaParentese) => {
                        self.pos += 1;
                        Ok(v)
                    }
                    _ => Err(Erro::FaltaFechar),
                }
            }
        }
    }
}

#[cfg(test)]
mod testes {
    use super::{Operador::*, Termo::*, *};
    use crate::colunas::ColunaProd::{self, Estoque, Vendas};

    fn valor(c: ColunaProd) -> Option<f64> {
        match c {
            Estoque => Some(100.0),
            Vendas => Some(30.0),
            _ => None,
        }
    }

    #[test]
    fn estoque_menos_vendas() {
        let f = [Coluna(Estoque), Operador(Subtracao), Coluna(Vendas)];
        assert_eq!(validar(&f), Ok(()));
        assert_eq!(avaliar(&f, valor), Some(70.0));
        assert_eq!(texto(&f), "Estoque − Vendas");
    }

    #[test]
    fn precedencia_parenteses_e_negativo() {
        // 100 − 30 × 2 = 40
        let f = [Coluna(Estoque), Operador(Subtracao), Coluna(Vendas), Operador(Multiplicacao), Numero(2.0)];
        assert_eq!(avaliar(&f, valor), Some(40.0));
        // (100 − 30) × 2 = 140
        let f = [AbreParentese, Coluna(Estoque), Operador(Subtracao), Coluna(Vendas), FechaParentese, Operador(Multiplicacao), Numero(2.0)];
        assert_eq!(avaliar(&f, valor), Some(140.0));
        assert_eq!(texto(&f), "(Estoque − Vendas) × 2");
        // −30 + 100 = 70
        let f = [Operador(Subtracao), Coluna(Vendas), Operador(Soma), Coluna(Estoque)];
        assert_eq!(avaliar(&f, valor), Some(70.0));
        // 100 ÷ 30 × 3 = 10 (da esquerda para a direita)
        let f = [Coluna(Estoque), Operador(Divisao), Coluna(Vendas), Operador(Multiplicacao), Numero(3.0)];
        assert!((avaliar(&f, valor).unwrap() - 10.0).abs() < 1e-9);
        assert_eq!(texto(&[Coluna(Estoque), Operador(Multiplicacao), Numero(1.5)]), "Estoque × 1,5");
        assert_eq!(texto(&[Coluna(Estoque), Operador(Divisao), Numero(20.0)]), "Estoque ÷ 20");
    }

    #[test]
    fn divisao_por_zero_fica_sem_valor() {
        let f = [Coluna(Estoque), Operador(Divisao), Numero(0.0)];
        assert_eq!(validar(&f), Ok(()));
        assert_eq!(avaliar(&f, valor), None);
        // Coluna sem valor também.
        assert_eq!(avaliar(&[Coluna(ColunaProd::PrecoVenda), Operador(Soma), Numero(1.0)], valor), None);
    }

    #[test]
    fn formulas_incompletas() {
        let erro = |f: &[Termo<ColunaProd>]| validar(f).unwrap_err();
        assert!(erro(&[]).contains("Monte"));
        assert!(erro(&[Numero(2.0)]).contains("pelo menos uma coluna"));
        assert!(erro(&[Coluna(Estoque), Operador(Subtracao)]).contains("termina numa operação"));
        assert!(erro(&[Coluna(Estoque), Coluna(Vendas)]).contains("Falta uma operação"));
        assert!(erro(&[AbreParentese, Coluna(Estoque)]).contains("fechar"));
        assert!(erro(&[Coluna(Estoque), FechaParentese]).contains("sem o"));
        assert!(erro(&[Operador(Multiplicacao), Coluna(Estoque)]).contains("antes da operação"));
        assert_eq!(avaliar(&[Coluna(Estoque), Coluna(Vendas)], valor), None);
    }

    #[test]
    fn formato_guardado() {
        let f = vec![Coluna(Estoque), Operador(Subtracao), Numero(2.5)];
        let v = serde_json::to_value(&f).unwrap();
        assert_eq!(v, serde_json::json!([{"Coluna": "Estoque"}, {"Operador": "Subtracao"}, {"Numero": 2.5}]));
        assert_eq!(serde_json::from_value::<Vec<Termo<ColunaProd>>>(v).unwrap(), f);
    }
}
