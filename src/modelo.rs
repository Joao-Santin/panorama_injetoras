//! Estruturas de dados lidas do eGestor. A leitura é tolerante: campos
//! ausentes viram 0/"" e números que venham como texto são convertidos.

use std::collections::HashMap;

use serde_json::Value;

pub fn num(v: &Value) -> f64 {
    match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => s.trim().replace(',', ".").parse().unwrap_or(0.0),
        Value::Bool(b) => f64::from(u8::from(*b)),
        _ => 0.0,
    }
}

pub fn texto(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Null => String::new(),
        outro => outro.to_string(),
    }
}

fn tags(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(texto).collect()).unwrap_or_default()
}

/// Os relatórios do eGestor devolvem até os códigos como texto.
fn inteiro(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.trim().parse().ok())
}

#[derive(Debug, Clone)]
pub struct Produto {
    pub codigo: i64,
    pub codigo_proprio: String,
    pub descricao: String,
    pub unidade: String,
    pub estoque: f64,
    pub estoque_minimo: f64,
    pub controlar_estoque: bool,
    pub peso_liquido: f64,
    pub peso_bruto: f64,
    pub preco_custo: f64,
    pub preco_venda: f64,
    pub tipo: String,
    pub tags: Vec<String>,
    /// 0 = produto sem categoria.
    pub cod_categoria: i64,
}

impl Produto {
    pub fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            codigo: v["codigo"].as_i64()?,
            codigo_proprio: texto(&v["codigoProprio"]),
            descricao: texto(&v["descricao"]),
            unidade: texto(&v["unidadeTributada"]),
            estoque: num(&v["estoque"]),
            estoque_minimo: num(&v["estoqueMinimo"]),
            controlar_estoque: v["controlarEstoque"].as_bool().unwrap_or(num(&v["controlarEstoque"]) != 0.0),
            peso_liquido: num(&v["pesoLiquido"]),
            peso_bruto: num(&v["pesoBruto"]),
            preco_custo: num(&v["precoCusto"]),
            preco_venda: num(&v["precoVenda"]),
            tipo: texto(&v["tipoProduto"]),
            tags: tags(&v["tags"]),
            cod_categoria: inteiro(&v["codCategoria"]).unwrap_or(0),
        })
    }
}

/// Um insumo da composição cadastrada de um produto (relatório `composicoes`).
#[derive(Debug, Clone)]
pub struct ItemComposicao {
    pub cod_insumo: i64,
    pub codigo_proprio: String,
    pub descricao: String,
    pub unidade: String,
    /// Consumo por unidade produzida, sem perda.
    pub quant: f64,
    pub perc_perda: f64,
}

impl ItemComposicao {
    fn from_json(v: &Value) -> Option<Self> {
        Some(Self {
            cod_insumo: inteiro(&v["codInsumo"])?,
            codigo_proprio: texto(&v["codProprio"]),
            descricao: texto(&v["insumo"]),
            unidade: texto(&v["unidade"]),
            quant: num(&v["quant"]),
            perc_perda: num(&v["pPerda"]),
        })
    }

    pub fn qtd_com_perda(&self) -> f64 {
        self.quant * (1.0 + self.perc_perda / 100.0)
    }

    /// Consumo total, já com perda, para produzir `qtd` unidades.
    pub fn qtd_para(&self, qtd: f64) -> f64 {
        self.qtd_com_perda() * qtd
    }
}

/// Agrupa o relatório `composicoes` por produto. O eGestor pode devolver o mesmo
/// produto em várias linhas, cada uma com parte dos insumos (ex.: a resina numa e
/// o master na outra), por isso as linhas são somadas, nunca sobrescritas.
pub fn composicoes_de_json(linhas: &[Value]) -> HashMap<i64, Vec<ItemComposicao>> {
    let mut mapa: HashMap<i64, Vec<ItemComposicao>> = HashMap::new();
    for linha in linhas {
        let Some(codigo) = inteiro(&linha["cod"]) else { continue };
        let itens: Vec<ItemComposicao> = linha["insumos"]
            .as_array()
            .map(|a| a.iter().filter_map(ItemComposicao::from_json).collect())
            .unwrap_or_default();
        if !itens.is_empty() {
            mapa.entry(codigo).or_default().extend(itens);
        }
    }
    mapa
}

#[derive(Debug, Clone)]
pub struct Insumo {
    pub cod_insumo: i64,
    pub codigo_proprio: String,
    pub descricao: String,
    pub categoria: String,
    /// Consumo por unidade produzida, já com perda.
    pub qtd_por_un: f64,
    pub perc_perda: f64,
    pub custo_unit: f64,
}

#[derive(Debug, Clone)]
pub struct ItemOp {
    pub cod_produto: i64,
    pub codigo_proprio: String,
    pub descricao: String,
    pub quant: f64,
    pub insumos: Vec<Insumo>,
}

impl ItemOp {
    /// Peso líquido de 1 peça, conforme o cadastro (0 se o produto não estiver cadastrado).
    pub fn peso_un(&self, produtos: &HashMap<i64, Produto>) -> f64 {
        produtos.get(&self.cod_produto).map_or(0.0, |p| p.peso_liquido)
    }

    /// Peso líquido de todas as peças deste item.
    pub fn peso(&self, produtos: &HashMap<i64, Produto>) -> f64 {
        self.quant * self.peso_un(produtos)
    }
}

#[derive(Debug, Clone)]
pub struct Op {
    pub codigo: i64,
    pub tags: Vec<String>,
    pub obs: String,
    pub dt_inicio: String,
    pub dt_entrega: String,
    pub dt_cad: String,
    pub valor_total: f64,
    pub itens: Vec<ItemOp>,
}

impl Op {
    /// Total de peças a produzir nesta OP.
    pub fn pecas(&self) -> f64 {
        self.itens.iter().map(|i| i.quant).sum()
    }

    /// Peso líquido total das peças desta OP.
    pub fn peso(&self, produtos: &HashMap<i64, Produto>) -> f64 {
        self.itens.iter().map(|i| i.peso(produtos)).sum()
    }

    pub fn from_json(v: &Value) -> Option<Self> {
        let itens = v["produtos"]
            .as_array()
            .map(|ps| {
                ps.iter()
                    .filter_map(|p| {
                        let insumos = p["insumos"]
                            .as_array()
                            .map(|is| {
                                is.iter()
                                    .filter_map(|i| {
                                        let quant = num(&i["quant"]);
                                        let perda = num(&i["pPerda"]);
                                        let com_perda = num(&i["qntComPerda"]);
                                        Some(Insumo {
                                            cod_insumo: i["codInsumo"].as_i64()?,
                                            codigo_proprio: texto(&i["codigoProprio"]),
                                            descricao: texto(&i["descricao"]),
                                            categoria: texto(&i["categoria"]),
                                            qtd_por_un: if com_perda > 0.0 {
                                                com_perda
                                            } else {
                                                quant * (1.0 + perda / 100.0)
                                            },
                                            perc_perda: perda,
                                            custo_unit: num(&i["custoInsumo"]),
                                        })
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        Some(ItemOp {
                            cod_produto: p["codProduto"].as_i64()?,
                            codigo_proprio: texto(&p["codigoProprio"]),
                            descricao: texto(&p["descricao"]),
                            quant: num(&p["quant"]),
                            insumos,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        Some(Self {
            codigo: v["codigo"].as_i64()?,
            tags: tags(&v["tags"]),
            obs: texto(&v["obs"]),
            dt_inicio: texto(&v["dtInicio"]),
            dt_entrega: texto(&v["dtEntrega"]),
            dt_cad: texto(&v["dtCad"]),
            valor_total: num(&v["valorTotal"]),
            itens,
        })
    }
}

/// Um produto num pedido de venda em orçamento (as linhas do mesmo produto no
/// mesmo pedido já vêm somadas).
#[derive(Debug, Clone, PartialEq)]
pub struct ItemVenda {
    /// Número do pedido de venda (PV) no eGestor.
    pub pv: i64,
    pub cliente: String,
    pub vendedor: String,
    pub dt_venda: String,
    pub dt_entrega: String,
    pub quant: f64,
}

/// Um pedido de venda concluído (situação "Venda"), só com o que o consumo por
/// período precisa. As linhas do mesmo produto já vêm somadas.
#[derive(Debug, Clone, PartialEq)]
pub struct VendaConcluida {
    pub pv: i64,
    /// `None` = data ausente ou inválida (a venda não entra em nenhum período).
    pub dt_venda: Option<chrono::NaiveDate>,
    /// Data de entrega; `None` = sem data (ou inválida).
    pub dt_entrega: Option<chrono::NaiveDate>,
    /// (código do produto, quantidade). Só os itens do tipo produto.
    pub itens: Vec<(i64, f64)>,
}

impl VendaConcluida {
    pub fn from_json(v: &Value) -> Option<Self> {
        let mut itens: Vec<(i64, f64)> = Vec::new();
        for p in v["produtos"].as_array().into_iter().flatten() {
            if !matches!(p["tipo"].as_str(), None | Some("produto")) {
                continue;
            }
            let Some(cod) = inteiro(&p["codProduto"]) else { continue };
            let quant = num(&p["quant"]);
            match itens.iter_mut().find(|(c, _)| *c == cod) {
                Some((_, q)) => *q += quant,
                None => itens.push((cod, quant)),
            }
        }
        itens.retain(|(_, q)| *q != 0.0);
        Some(Self {
            pv: inteiro(&v["codigo"])?,
            dt_venda: data_iso(&v["dtVenda"]),
            dt_entrega: data_iso(&v["dtEntrega"]),
            itens,
        })
    }
}

/// "2026-11-03" (ou "2026-11-03 10:00:00") → data; vazio, "0000-00-00" etc. → `None`.
fn data_iso(v: &Value) -> Option<chrono::NaiveDate> {
    chrono::NaiveDate::parse_from_str(texto(v).get(..10).unwrap_or(""), "%Y-%m-%d").ok()
}

/// Quantidade programada a produzir de cada produto: soma das linhas das `ops`
/// (as OPs em aberto). Um produto em várias OPs, ou em várias linhas da mesma, soma tudo.
pub fn programado_por_produto(ops: &[Op]) -> HashMap<i64, f64> {
    let mut total = HashMap::new();
    for item in ops.iter().flat_map(|o| &o.itens) {
        *total.entry(item.cod_produto).or_insert(0.0) += item.quant;
    }
    total
}

/// Pedidos de venda em orçamento, por produto. Cada lista vem pelo nº do PV.
/// Só os itens do tipo produto (serviços ficam de fora). Pedidos com a tag
/// "arquivado" (sem diferenciar maiúsculas) viraram só arquivo e são ignorados.
/// O servidor já não grava esses; aqui vale para os que ele guardou antes.
pub fn vendas_por_produto(vendas: &[Value]) -> HashMap<i64, Vec<ItemVenda>> {
    let mut mapa: HashMap<i64, Vec<ItemVenda>> = HashMap::new();
    for v in vendas.iter().filter(|v| !tags(&v["tags"]).iter().any(|t| t.eq_ignore_ascii_case("arquivado"))) {
        let Some(pv) = inteiro(&v["codigo"]) else { continue };
        for p in v["produtos"].as_array().into_iter().flatten() {
            if !matches!(p["tipo"].as_str(), None | Some("produto")) {
                continue;
            }
            let Some(cod) = inteiro(&p["codProduto"]) else { continue };
            let quant = num(&p["quant"]);
            let lista = mapa.entry(cod).or_default();
            match lista.iter_mut().find(|i| i.pv == pv) {
                Some(i) => i.quant += quant,
                None => lista.push(ItemVenda {
                    pv,
                    cliente: texto(&v["nomeContato"]),
                    vendedor: texto(&v["nomeVendedor"]),
                    dt_venda: texto(&v["dtVenda"]),
                    dt_entrega: texto(&v["dtEntrega"]),
                    quant,
                }),
            }
        }
    }
    for lista in mapa.values_mut() {
        lista.retain(|i| i.quant != 0.0);
        lista.sort_by_key(|i| i.pv);
    }
    mapa.retain(|_, l| !l.is_empty());
    mapa
}

#[cfg(test)]
mod testes {
    use serde_json::json;

    use super::*;

    #[test]
    fn programado_soma_as_linhas_das_ops() {
        let item = |cod_produto, quant| ItemOp {
            cod_produto,
            codigo_proprio: String::new(),
            descricao: String::new(),
            quant,
            insumos: vec![],
        };
        let op = |codigo, itens| Op {
            codigo,
            tags: vec![],
            obs: String::new(),
            dt_inicio: String::new(),
            dt_entrega: String::new(),
            dt_cad: String::new(),
            valor_total: 0.0,
            itens,
        };
        let ops = [op(1, vec![item(10, 100.0), item(20, 5.0), item(10, 50.0)]), op(2, vec![item(10, 25.0)])];
        let p = programado_por_produto(&ops);
        assert_eq!(p.len(), 2);
        assert_eq!(p[&10], 175.0);
        assert_eq!(p[&20], 5.0);
    }

    #[test]
    fn vendas_em_orcamento_por_produto() {
        let vendas = [
            json!({"codigo": 775, "nomeContato": "PRIME 2", "nomeVendedor": "Celma", "dtVenda": "2026-11-19", "dtEntrega": "2026-12-02",
                "produtos": [
                    {"codProduto": 451, "tipo": "produto", "quant": 1000},
                    {"codProduto": 451, "tipo": "produto", "quant": "500"},
                    {"codProduto": 459, "tipo": "produto", "quant": 200},
                    {"codProduto": 9, "tipo": "servico", "quant": 1},
                ]}),
            json!({"codigo": 700, "nomeContato": "AAVA", "produtos": [{"codProduto": 451, "quant": 30}]}),
            json!({"codigo": 701, "tags": ["Arquivado"], "produtos": [{"codProduto": 451, "quant": 99}]}),
        ];
        let mapa = vendas_por_produto(&vendas);
        let capa = &mapa[&451];
        assert_eq!(capa.iter().map(|i| (i.pv, i.quant)).collect::<Vec<_>>(), [(700, 30.0), (775, 1500.0)]);
        assert_eq!((capa[1].cliente.as_str(), capa[1].dt_entrega.as_str()), ("PRIME 2", "2026-12-02"));
        assert_eq!(mapa[&459][0].quant, 200.0);
        assert!(!mapa.contains_key(&9), "serviço não conta");
    }

    #[test]
    fn venda_concluida_soma_as_linhas_e_ignora_servicos() {
        let v = VendaConcluida::from_json(&json!({"codigo": "812", "dtVenda": "2026-11-03", "dtEntrega": "2026-11-10", "produtos": [
            {"codProduto": 10, "tipo": "produto", "quant": "2"},
            {"codProduto": 10, "tipo": "produto", "quant": 3},
            {"codProduto": 9, "tipo": "servico", "quant": 1},
            {"codProduto": 11, "quant": 0},
        ]}))
        .unwrap();
        assert_eq!(v.pv, 812);
        assert_eq!(v.dt_venda, chrono::NaiveDate::from_ymd_opt(2026, 11, 3));
        assert_eq!(v.dt_entrega, chrono::NaiveDate::from_ymd_opt(2026, 11, 10));
        assert_eq!(v.itens, [(10, 5.0)]);
        let sem_data = VendaConcluida::from_json(&json!({"codigo": 1, "dtVenda": "0000-00-00"})).unwrap();
        assert_eq!((sem_data.dt_venda, sem_data.dt_entrega), (None, None));
    }

    #[test]
    fn composicao_em_varias_linhas_e_somada() {
        let linhas = [
            json!({"cod": "1004", "produto": "  PORTA CHUPETA", "insumos": [
                {"codInsumo": "50", "insumo": "RESINA", "codProprio": "3000050", "unidade": "KG", "quant": "0.022207", "pPerda": "0.0000"}
            ]}),
            json!({"cod": "1004", "produto": "  PORTA CHUPETA", "insumos": [
                {"codInsumo": "140", "insumo": "MASTER", "codProprio": "3000140", "unidade": "KG", "quant": "0.000453", "pPerda": "20.0000"}
            ]}),
            json!({"cod": "7", "produto": "SEM INSUMOS", "insumos": []}),
        ];
        let mapa = composicoes_de_json(&linhas);

        let itens = &mapa[&1004];
        assert_eq!(itens.iter().map(|i| i.cod_insumo).collect::<Vec<_>>(), [50, 140]);
        assert_eq!(itens[0].qtd_com_perda(), 0.022207);
        assert!((itens[1].qtd_com_perda() - 0.000453 * 1.2).abs() < 1e-12);
        assert!(!mapa.contains_key(&7), "sem insumos = sem composição");
    }

    #[test]
    fn consumo_para_uma_quantidade_inclui_a_perda() {
        let linhas = [json!({"cod": "1", "insumos": [
            {"codInsumo": "2", "insumo": "X", "quant": "2", "pPerda": "10"}
        ]})];
        let mapa = composicoes_de_json(&linhas);
        assert!((mapa[&1][0].qtd_para(100.0) - 220.0).abs() < 1e-9);
    }

    #[test]
    fn pecas_e_peso_da_op() {
        // O produto 2 não está no cadastro: conta nas peças, mas pesa 0.
        let produtos: HashMap<i64, Produto> =
            [Produto::from_json(&json!({"codigo": 1, "pesoLiquido": 0.5})).unwrap()].into_iter().map(|p| (p.codigo, p)).collect();
        let op = Op::from_json(&json!({"codigo": 9, "produtos": [
            {"codProduto": 1, "quant": 10},
            {"codProduto": 2, "quant": 3},
        ]}))
        .unwrap();

        assert_eq!(op.pecas(), 13.0);
        assert_eq!(op.peso(&produtos), 5.0);
        assert_eq!(op.itens[0].peso_un(&produtos), 0.5);
        assert_eq!(op.itens[1].peso_un(&produtos), 0.0);
    }
}
