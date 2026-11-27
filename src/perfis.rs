//! Perfis de visualização das abas Necessidades e Produtos
//! (`/api/panorama/perfis/{tabela}` no servidor).
//!
//! Um perfil guarda, com um nome, os filtros e as colunas (ordem, visibilidade
//! e cores) da tabela. Fica no banco do servidor, ligado à conta que o criou:
//! cada conta só vê e usa os próprios perfis.

use anyhow::Result;
use reqwest::Method;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};

use crate::{api::Servidor, filtro::Filtro, gui::OrdemNec};

/// O que o perfil guarda. Os campos que não são da tabela do perfil ficam no padrão
/// (ex.: `so_usados` num perfil de Necessidades).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Visao {
    /// Configuração de colunas como o servidor guarda (`ConfigColunas`); `null` = padrão.
    pub colunas: Value,
    pub filtro: Filtro,
    /// Necessidades: "Somente com falta".
    pub so_faltas: bool,
    /// Produtos: "Somente itens usados nas OPs em aberto".
    pub so_usados: bool,
    /// Produtos: "Somente com estoque negativo".
    pub so_negativos: bool,
    /// "Juntar locais (almoxarifado...)", nas duas abas.
    pub juntar_locais: bool,
    /// Necessidades: ordenação da tabela (`None` = a padrão).
    pub ordem: Option<OrdemNec>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Perfil {
    pub id: i64,
    pub nome: String,
    #[serde(deserialize_with = "visao_tolerante")]
    pub config: Visao,
    pub atualizado_em: String,
}

/// Um perfil salvo por uma versão com outros campos (ou estragado) não impede de
/// ler a lista: o que não der para ler fica no padrão.
fn visao_tolerante<'de, D: Deserializer<'de>>(d: D) -> Result<Visao, D::Error> {
    let v = Value::deserialize(d)?;
    Ok(serde_json::from_value(v).unwrap_or_default())
}

fn caminho(tabela: &str) -> String {
    format!("/api/panorama/perfis/{tabela}")
}

/// Perfis da conta nesta tabela, por nome.
pub fn listar(tabela: &str) -> Result<Vec<Perfil>> {
    Servidor::new()?.get(&caminho(tabela))
}

/// Cria o perfil e devolve o id dele.
pub fn criar(tabela: &str, nome: &str, visao: &Visao) -> Result<i64> {
    let corpo = json!({ "nome": nome, "config": visao });
    let r = Servidor::new()?.enviar(Method::POST, &caminho(tabela), Some(&corpo))?.unwrap_or_default();
    Ok(serde_json::from_value::<Perfil>(r)?.id)
}

/// Troca o que o perfil guarda pela visão de agora.
pub fn atualizar(tabela: &str, id: i64, visao: &Visao) -> Result<()> {
    let corpo = json!({ "config": visao });
    Servidor::new()?.enviar(Method::PUT, &format!("{}/{id}", caminho(tabela)), Some(&corpo))?;
    Ok(())
}

pub fn excluir(tabela: &str, id: i64) -> Result<()> {
    Servidor::new()?.enviar(Method::DELETE, &format!("{}/{id}", caminho(tabela)), None::<&()>)?;
    Ok(())
}

/// Texto do histórico para `perfil_criado`, `perfil_atualizado` e `perfil_excluido`.
pub fn descrever_mudanca(acao: &str, d: &Value) -> String {
    let verbo = match acao {
        "perfil_criado" => "Criou",
        "perfil_atualizado" => "Atualizou",
        _ => "Excluiu",
    };
    let aba = match d["tabela"].as_str() {
        Some("necessidades") => "Necessidades",
        Some("produtos") => "Produtos",
        Some(t) => t,
        None => "?",
    };
    format!("{verbo} o perfil de visualização \"{}\" ({aba})", d["nome"].as_str().unwrap_or("?"))
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::filtro::{AcaoFiltro, TipoUso};

    #[test]
    fn guarda_e_le_a_visao() {
        let mut filtro = Filtro::default();
        filtro.aplicar(AcaoFiltro::Prefixo("21".into()));
        filtro.aplicar(AcaoFiltro::AdicionarTag("Prime".into()));
        filtro.aplicar(AcaoFiltro::Tipo(Some(TipoUso::ProdutoFinal)));
        let v = Visao {
            colunas: json!({"colunas": [["Material", true]]}),
            filtro,
            so_faltas: true,
            ordem: Some(OrdemNec::Falta),
            ..Visao::default()
        };
        let lida: Visao = serde_json::from_value(serde_json::to_value(&v).unwrap()).unwrap();
        assert_eq!(lida, v);
    }

    #[test]
    fn perfil_com_config_estranha_ainda_e_lido() {
        let p: Perfil = serde_json::from_value(json!({
            "id": 7, "nome": "Compras", "config": {"filtro": {"prefixo": 21}, "so_faltas": true},
            "criado_em": "2026-11-24T12:00:00Z", "atualizado_em": "2026-11-24T12:00:00Z"
        }))
        .unwrap();
        assert_eq!((p.id, p.nome.as_str()), (7, "Compras"));
        assert_eq!(p.config, Visao::default());

        // Campos que faltam ficam no padrão.
        let v: Visao = serde_json::from_value(json!({"so_faltas": true})).unwrap();
        assert!(v.so_faltas && v.filtro == Filtro::default() && v.colunas.is_null());
    }

    #[test]
    fn descreve_no_historico() {
        let d = json!({"tabela": "produtos", "nome": "Estoque"});
        assert_eq!(descrever_mudanca("perfil_criado", &d), "Criou o perfil de visualização \"Estoque\" (Produtos)");
        assert_eq!(descrever_mudanca("perfil_excluido", &d), "Excluiu o perfil de visualização \"Estoque\" (Produtos)");
    }
}
