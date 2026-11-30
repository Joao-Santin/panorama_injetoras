//! Dados do eGestor lidos do servidor + análise. Usado tanto pela interface
//! gráfica quanto pelo modo linha de comando.
//!
//! Quem busca no eGestor é o servidor (sozinho, de tempos em tempos, ou quando
//! um programa pede com `pedir_atualizacao`); aqui só se lê o que está gravado.

use std::{collections::HashMap, path::PathBuf};

use anyhow::Result;
use reqwest::Method;
use serde::Deserialize;
use serde_json::Value;

use crate::{
    api::{ErroHttp, Servidor},
    calculo::{self, Resultado},
    modelo::{self, ItemComposicao, ItemVenda, Op, Produto, VendaConcluida},
    relatorio::{self, Totais},
};

/// Dados do eGestor como o servidor guardou (o JSON de cada registro é o do eGestor).
#[derive(Debug, Clone)]
pub struct DadosBrutos {
    pub gerado_em: String,
    pub ops: Vec<Value>,
    pub produtos: Vec<Value>,
    /// Relatório `composicoes`. `None` = ainda não coletado.
    pub composicoes: Option<Vec<Value>>,
    pub categorias: Vec<Value>,
    /// Pedidos de venda em orçamento. `None` = o servidor ainda não guarda vendas.
    pub vendas: Option<Vec<Value>>,
    /// Pedidos de venda concluídos. `None` = o servidor ainda não guarda vendas concluídas.
    pub vendas_concluidas: Option<Vec<Value>>,
}

#[derive(Debug, Clone)]
pub struct Progresso {
    pub etapa: String,
    /// 0.0 ..= 1.0
    pub fracao: f32,
}

pub fn pasta_saida() -> PathBuf {
    PathBuf::from(std::env::var("SAIDA_DIR").unwrap_or_else(|_| "relatorios".into()))
}

#[derive(Debug, Deserialize)]
struct StatusFonte {
    ultima_ok_em: Option<String>,
}

#[derive(Debug, Deserialize)]
struct StatusSync {
    egestor: StatusFonte,
}

/// "2026-11-10T18:34:39.7Z" → "10/11/2026 15:34" (hora local).
fn data_local(iso: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(iso)
        .map(|d| d.with_timezone(&chrono::Local).format("%d/%m/%Y %H:%M").to_string())
        .unwrap_or_else(|_| iso.to_string())
}

/// Lê do servidor as OPs em aberto, o cadastro de produtos, as composições e as
/// categorias. `None` = o servidor ainda não terminou nenhuma sincronização do eGestor.
pub fn carregar(srv: &Servidor) -> Result<Option<DadosBrutos>> {
    let status: StatusSync = srv.get("/api/sync")?;
    let Some(quando) = status.egestor.ultima_ok_em else { return Ok(None) };
    Ok(Some(DadosBrutos {
        gerado_em: data_local(&quando),
        ops: srv.get("/api/dados/egestor/producao?abertas=true")?,
        produtos: srv.get("/api/dados/egestor/produtos")?,
        composicoes: Some(srv.get("/api/dados/egestor/composicoes")?),
        categorias: srv.get("/api/dados/egestor/categorias")?,
        vendas: opcional(srv.get("/api/dados/egestor/vendas"))?,
        vendas_concluidas: opcional(srv.get("/api/dados/egestor/vendas_concluidas"))?,
    }))
}

/// Recurso que um servidor mais antigo não tem (404) vira `None`: o resto funciona igual.
fn opcional<T>(r: Result<T>) -> Result<Option<T>> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.downcast_ref::<ErroHttp>().is_some_and(|h| h.status == 404) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Pede ao servidor para buscar de novo no eGestor (`"egestor"`) ou no Trello
/// (`"trello"`). Responde na hora; o andamento chega pelos avisos do servidor.
pub fn pedir_atualizacao(srv: &Servidor, fonte: &str) -> Result<()> {
    srv.enviar(Method::POST, &format!("/api/sync/{fonte}"), None::<&()>)?;
    Ok(())
}

/// Tudo que a interface/relatório precisa, já calculado.
pub struct Analise {
    pub gerado_em: String,
    pub ops: Vec<Op>,
    pub produtos: HashMap<i64, Produto>,
    /// Composição cadastrada de cada produto. `None` = ainda não coletada (cache antigo).
    pub composicoes: Option<HashMap<i64, Vec<ItemComposicao>>>,
    pub categorias: HashMap<i64, String>,
    /// Pedidos de venda em orçamento de cada produto. `None` = o servidor não tem vendas.
    pub vendas: Option<HashMap<i64, Vec<ItemVenda>>>,
    /// Pedidos de venda concluídos. `None` = o servidor não tem vendas concluídas.
    pub vendas_concluidas: Option<Vec<VendaConcluida>>,
    /// Quantidade programada de cada produto nas OPs em aberto.
    pub programado: HashMap<i64, f64>,
    pub res: Resultado,
    pub tot: Totais,
}

impl Analise {
    pub fn de(d: &DadosBrutos) -> Self {
        let mut ops: Vec<Op> = d.ops.iter().filter_map(Op::from_json).collect();
        ops.sort_by_key(|o| o.codigo);
        let produtos: HashMap<i64, Produto> =
            d.produtos.iter().filter_map(Produto::from_json).map(|p| (p.codigo, p)).collect();
        let res = calculo::calcular(&ops, &produtos);
        let tot = relatorio::totais(&ops, &produtos, &res);
        let composicoes = d.composicoes.as_deref().map(modelo::composicoes_de_json);
        let categorias = d
            .categorias
            .iter()
            .filter_map(|c| Some((c["codigo"].as_i64()?, modelo::texto(&c["nome"]))))
            .collect();
        let vendas = d.vendas.as_deref().map(modelo::vendas_por_produto);
        let vendas_concluidas =
            d.vendas_concluidas.as_deref().map(|v| v.iter().filter_map(VendaConcluida::from_json).collect());
        let programado = modelo::programado_por_produto(&ops);
        Self {
            gerado_em: d.gerado_em.clone(),
            ops,
            produtos,
            composicoes,
            categorias,
            vendas,
            vendas_concluidas,
            programado,
            res,
            tot,
        }
    }

    /// Quantidade programada do produto nas OPs em aberto (0 se não estiver em nenhuma).
    pub fn programado_de(&self, cod_produto: i64) -> f64 {
        self.programado.get(&cod_produto).copied().unwrap_or(0.0)
    }

    /// Pedidos de venda em orçamento do produto (vazio se não houver).
    pub fn vendas_de(&self, cod_produto: i64) -> &[ItemVenda] {
        self.vendas.as_ref().and_then(|m| m.get(&cod_produto)).map_or(&[], Vec::as_slice)
    }

    /// Soma das quantidades do produto nos pedidos de venda em orçamento.
    pub fn total_vendas(&self, cod_produto: i64) -> f64 {
        self.vendas_de(cod_produto).iter().map(|i| i.quant).sum()
    }

    /// Nome da categoria de um produto do cadastro.
    pub fn categoria_de(&self, cod_categoria: i64) -> &str {
        match self.categorias.get(&cod_categoria) {
            Some(nome) => nome,
            None if cod_categoria == 0 => "Sem categoria",
            None => "—",
        }
    }

    /// Gera a planilha Excel e devolve o caminho.
    pub fn exportar_excel(&self) -> Result<PathBuf> {
        let dir = pasta_saida();
        std::fs::create_dir_all(&dir)?;
        let nome = format!("necessidades_materiais_{}.xlsx", chrono::Local::now().format("%Y-%m-%d_%H%M%S"));
        let caminho = dir.join(nome);
        relatorio::gerar(
            &caminho.to_string_lossy(),
            &self.gerado_em,
            &self.ops,
            &self.produtos,
            &self.res,
            &self.tot,
        )?;
        Ok(caminho)
    }
}
