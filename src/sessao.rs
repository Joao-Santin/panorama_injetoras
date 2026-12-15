//! Sessão deste computador: como as telas estavam ao fechar o programa (buscas,
//! filtros, ordenações, perfil em uso, opções "Somente...", painéis abertos,
//! itens selecionados...), para voltar igual na próxima abertura.
//!
//! Fica só neste computador, em `%APPDATA%\panorama_injetados\sessao.json` (ao
//! lado do `config.json`), e não vai para o servidor. É gravada a cada mudança,
//! numa thread à parte, então fechar o programa de qualquer jeito não perde nada.
//!
//! Tudo tem `#[serde(default)]`: um arquivo de uma versão mais antiga (ou
//! estragado) só deixa no padrão o que não der para ler.

use std::{collections::BTreeSet, path::PathBuf, sync::mpsc};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::{
    colunas::{ColunaNec, ColunaProd},
    config,
    consumo::{BaseData, Periodo},
    filtro::Filtro,
    grafico_vendas,
    gui::{FiltroGrav, OrdemNec, OrdemOp, SubConfig, VisaoComposicao},
    ordenacao::OrdemColuna,
    qualidade,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sessao {
    pub escuro: bool,

    // Necessidades
    pub busca_nec: String,
    pub so_faltas: bool,
    pub ordem_nec: OrdemNec,
    pub ordem_col_nec: Option<OrdemColuna<ColunaNec>>,
    pub filtro_nec: Filtro,
    pub periodo_nec: Option<PeriodoSalvo>,
    pub base_nec: BaseData,
    pub juntar_locais_nec: bool,
    pub perfil_nec: Option<i64>,
    pub modo_filtro_nec: bool,
    pub modo_config_nec: bool,
    pub modo_simulacoes: bool,
    pub material_sel: Option<i64>,
    pub grupo_ops: BTreeSet<i64>,
    pub busca_sim: String,
    pub qtd_sim: String,
    pub sim_aberta: Option<u64>,

    // OPs em aberto
    pub busca_op: String,
    pub so_ops_falta: bool,
    pub ordem_op: OrdemOp,
    pub op_sel: Option<i64>,

    // Alertas
    pub filtro_grav: FiltroGrav,

    // Produtos
    pub busca_prod: String,
    pub so_usados: bool,
    pub so_negativos: bool,
    pub juntar_locais: bool,
    pub ordem_col_prod: Option<OrdemColuna<ColunaProd>>,
    pub filtro_prod: Filtro,
    pub periodo_prod: Option<PeriodoSalvo>,
    pub base_prod: BaseData,
    pub perfil_prod: Option<i64>,
    pub modo_filtro_prod: bool,
    pub modo_config_prod: bool,
    pub produto_sel: Option<i64>,
    pub pagina_prod: usize,
    pub visao_composicao: VisaoComposicao,
    pub qtd_pecas: String,
    pub grafico_vendas: grafico_vendas::Salvo,

    // Qualidade
    pub qualidade_sub: qualidade::Sub,
    pub busca_qualidade: String,
    pub busca_checklists: String,

    // Configurações
    pub cfg_sub: SubConfig,
    /// Histórico: de quem mostrar (`None` = de todos).
    pub hist_usuario: Option<String>,
}

impl Default for Sessao {
    /// Como o programa abre sem sessão guardada.
    fn default() -> Self {
        Self {
            escuro: true,
            busca_nec: String::new(),
            so_faltas: false,
            ordem_nec: OrdemNec::PADRAO,
            ordem_col_nec: None,
            filtro_nec: Filtro::default(),
            periodo_nec: None,
            base_nec: BaseData::default(),
            juntar_locais_nec: false,
            perfil_nec: None,
            modo_filtro_nec: false,
            modo_config_nec: false,
            modo_simulacoes: false,
            material_sel: None,
            grupo_ops: BTreeSet::new(),
            busca_sim: String::new(),
            qtd_sim: String::new(),
            sim_aberta: None,
            busca_op: String::new(),
            so_ops_falta: false,
            ordem_op: OrdemOp::Numero,
            op_sel: None,
            filtro_grav: FiltroGrav::Todas,
            busca_prod: String::new(),
            so_usados: false,
            so_negativos: false,
            juntar_locais: false,
            ordem_col_prod: None,
            filtro_prod: Filtro::default(),
            periodo_prod: None,
            base_prod: BaseData::default(),
            perfil_prod: None,
            modo_filtro_prod: false,
            modo_config_prod: false,
            produto_sel: None,
            pagina_prod: 0,
            visao_composicao: VisaoComposicao::Direta,
            qtd_pecas: "1".into(),
            grafico_vendas: grafico_vendas::Salvo::default(),
            qualidade_sub: qualidade::Sub::default(),
            busca_qualidade: String::new(),
            busca_checklists: String::new(),
            cfg_sub: SubConfig::Geral,
            hist_usuario: None,
        }
    }
}

/// Período da "Venda por Período", com as datas como texto (AAAA-MM-DD).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodoSalvo {
    pub de: String,
    pub ate: String,
}

const FORMATO_DATA: &str = "%Y-%m-%d";

impl PeriodoSalvo {
    pub fn de(p: Periodo) -> Self {
        Self { de: p.de.format(FORMATO_DATA).to_string(), ate: p.ate.format(FORMATO_DATA).to_string() }
    }

    /// `None` se alguma data estiver estragada ou o início vier depois do fim.
    pub fn periodo(&self) -> Option<Periodo> {
        let de = NaiveDate::parse_from_str(&self.de, FORMATO_DATA).ok()?;
        let ate = NaiveDate::parse_from_str(&self.ate, FORMATO_DATA).ok()?;
        (de <= ate).then_some(Periodo { de, ate })
    }
}

fn caminho() -> PathBuf {
    config::caminho().with_file_name("sessao.json")
}

/// Sessão guardada neste computador (a padrão se não houver ou não der para ler).
pub fn ler() -> Sessao {
    std::fs::read_to_string(caminho()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Thread que grava a sessão. Se chegarem várias seguidas (ex.: digitando numa
/// busca), grava só a última.
pub fn iniciar_gravador() -> mpsc::Sender<Sessao> {
    let (tx, rx) = mpsc::channel::<Sessao>();
    std::thread::spawn(move || {
        while let Ok(mut s) = rx.recv() {
            while let Ok(mais_nova) = rx.try_recv() {
                s = mais_nova;
            }
            if let Err(e) = gravar(&s) {
                eprintln!("Não consegui gravar a sessão: {e:#}");
            }
        }
    });
    tx
}

fn gravar(s: &Sessao) -> anyhow::Result<()> {
    let p = caminho();
    if let Some(pasta) = p.parent() {
        std::fs::create_dir_all(pasta)?;
    }
    // Grava num arquivo ao lado e troca: fechar no meio não deixa o arquivo pela metade.
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(s)?)?;
    std::fs::rename(&tmp, &p)?;
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{colunas::Coluna, filtro::AcaoFiltro, ordenacao::Direcao};

    #[test]
    fn guarda_e_le_a_sessao() {
        let mut s = Sessao { busca_op: "1234".into(), ordem_op: OrdemOp::Maquina, so_usados: true, ..Sessao::default() };
        s.filtro_prod.aplicar(AcaoFiltro::Prefixo("21".into()));
        s.ordem_col_prod = Some(OrdemColuna { coluna: ColunaProd::PADRAO[0].0, direcao: Direcao::Decrescente });
        s.grupo_ops.insert(55);
        s.periodo_prod = Some(PeriodoSalvo::de(Periodo {
            de: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            ate: NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
        }));
        let lida: Sessao = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(lida, s);
    }

    #[test]
    fn arquivo_antigo_ou_incompleto_fica_no_padrao() {
        let s: Sessao = serde_json::from_str(r#"{"busca_op": "77", "campo_que_nao_existe": 1}"#).unwrap();
        assert_eq!(s.busca_op, "77");
        assert!(s.escuro);
        assert_eq!(s.qtd_pecas, "1");
    }

    #[test]
    fn periodo_estragado_e_ignorado() {
        assert!(PeriodoSalvo { de: "2026-13-01".into(), ate: "2026-12-01".into() }.periodo().is_none());
        assert!(PeriodoSalvo { de: "2026-12-02".into(), ate: "2026-12-01".into() }.periodo().is_none());
    }
}
