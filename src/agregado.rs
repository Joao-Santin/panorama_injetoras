//! "Estoque Agregado": quanto de cada item já está montado dentro do estoque dos
//! produtos que o levam na composição, em todos os níveis.
//!
//! Ex.: 3100104 vai 2 em 2100088, 2100090 e 4100175. Com estoque de 2.043, 36 e
//! 3.500 deles, o agregado de 3100104 é 2.043 × 2 + 36 × 2 + 3.500 × 2 = 11.158.
//!
//! A conta usa a quantidade da composição sem a perda: a perda é do processo, e o
//! que está no estoque já leva só o que ficou na peça. Estoque zerado ou negativo
//! não agrega nada.

use std::collections::HashMap;

use crate::{
    locais::Locais,
    modelo::{ItemComposicao, Produto},
};

/// Um produto em estoque que leva o item na composição.
#[derive(Debug, Clone, PartialEq)]
pub struct Parcela {
    /// Código do produto em estoque.
    pub de: i64,
    pub estoque: f64,
    /// Quanto do item vai em uma unidade dele (somando todos os níveis).
    pub por_unidade: f64,
}

impl Parcela {
    pub fn total(&self) -> f64 {
        self.estoque * self.por_unidade
    }
}

/// Item → produtos em estoque que o levam, em ordem de código.
pub fn calcular(
    produtos: &HashMap<i64, Produto>,
    composicoes: Option<&HashMap<i64, Vec<ItemComposicao>>>,
    locais: &Locais,
) -> HashMap<i64, Vec<Parcela>> {
    let Some(composicoes) = composicoes else { return HashMap::new() };
    let copia_de: HashMap<i64, i64> =
        locais.outros.iter().flat_map(|(alvo, v)| v.iter().map(move |x| (x.codigo, *alvo))).collect();
    // A cópia sem composição própria (almoxarifado...) é o mesmo produto do pai.
    let itens = |cod: i64| -> &[ItemComposicao] {
        composicoes
            .get(&cod)
            .or_else(|| copia_de.get(&cod).and_then(|pai| composicoes.get(pai)))
            .map_or(&[], Vec::as_slice)
    };
    let mut codigos: Vec<&Produto> = produtos.values().filter(|p| p.estoque > 0.0).collect();
    codigos.sort_by_key(|p| p.codigo);
    let mut mapa: HashMap<i64, Vec<Parcela>> = HashMap::new();
    for p in codigos {
        let mut por_unidade = HashMap::new();
        abrir(p.codigo, 1.0, &itens, &mut vec![p.codigo], &mut por_unidade);
        for (insumo, q) in por_unidade {
            mapa.entry(insumo).or_default().push(Parcela { de: p.codigo, estoque: p.estoque, por_unidade: q });
        }
    }
    mapa
}

/// Soma em `total` quanto de cada item vai em `qtd` de `cod`. `caminho` evita laço em
/// cadastro circular.
fn abrir<'a>(
    cod: i64,
    qtd: f64,
    itens: &impl Fn(i64) -> &'a [ItemComposicao],
    caminho: &mut Vec<i64>,
    total: &mut HashMap<i64, f64>,
) {
    for i in itens(cod) {
        let q = i.quant * qtd;
        if q == 0.0 || caminho.contains(&i.cod_insumo) {
            continue;
        }
        *total.entry(i.cod_insumo).or_insert(0.0) += q;
        caminho.push(i.cod_insumo);
        abrir(i.cod_insumo, q, itens, caminho, total);
        caminho.pop();
    }
}

#[cfg(test)]
mod testes {
    use serde_json::json;

    use super::*;
    use crate::modelo::composicoes_de_json;

    fn produto(codigo: i64, estoque: f64) -> Produto {
        Produto {
            codigo,
            codigo_proprio: String::new(),
            descricao: String::new(),
            unidade: "UN".into(),
            estoque,
            estoque_minimo: 0.0,
            controlar_estoque: true,
            peso_liquido: 0.0,
            peso_bruto: 0.0,
            preco_custo: 0.0,
            preco_venda: 0.0,
            tipo: String::new(),
            tags: Vec::new(),
            cod_categoria: 0,
        }
    }

    #[test]
    fn soma_o_item_montado_em_cada_produto() {
        // A perda de 10% não entra: o estoque já está montado.
        let linha = |prod: i64, insumo: i64, quant: f64| {
            json!({"cod": prod.to_string(), "insumos": [{"codInsumo": insumo.to_string(), "quant": quant.to_string(), "pPerda": "10"}]})
        };
        let comp = composicoes_de_json(&[
            linha(2100088, 4100175, 1.0),
            linha(2100090, 3100104, 2.0),
            linha(4100175, 3100104, 2.0),
        ]);
        let produtos: HashMap<i64, Produto> =
            [produto(2100088, 2043.0), produto(2100090, 36.0), produto(4100175, 3500.0), produto(3100104, 99.0)]
                .into_iter()
                .map(|p| (p.codigo, p))
                .collect();
        let a = calcular(&produtos, Some(&comp), &Locais::default());
        let parcelas = &a[&3100104];
        assert_eq!(parcelas.iter().map(|p| p.de).collect::<Vec<_>>(), [2100088, 2100090, 4100175]);
        assert_eq!(parcelas.iter().map(Parcela::total).sum::<f64>(), 11158.0);
    }
}
