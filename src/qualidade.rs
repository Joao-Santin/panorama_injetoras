//! Aba Qualidade. Subtelas:
//!
//! - **Dados P/ OP** (`/api/panorama/dados-op` no servidor): para um ou mais
//!   produtos (um "grupo"), o nível de criticidade (1 a 6), a checklist de
//!   criticidade, a checklist de setup, a FIQI, o tipo de volume (um produto do
//!   cadastro, ex.: a caixa), a quantidade por volume e as atenções.
//!   Cada produto fica em no máximo um registro. O terminal de operação lê esses
//!   dados; só grava quem tem a tela Qualidade liberada.
//! - **CheckLists Inspeção Qualidade**: modelos de checklist (ver `checklists`).
//! - **FIQI** (Ficha Inspeção Qualidade Individual): ferramentas, inspeção, operação,
//!   observações e anexos (ver `fiqi`). Cada registro de Dados P/ OP escolhe a FIQI dos produtos.

use std::collections::HashMap;

use anyhow::Result;
use iced::{
    Alignment::Center,
    Element,
    Length::{Fill, FillPortion},
    Task,
    widget::{Column, button, column, container, pick_list, row, scrollable, space, text, text_editor, text_input},
};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    fontes::{self, ComFonte, Tipo},
    api::{ErroHttp, Servidor},
    checklists::{self, Checklists},
    fiqi::{self, Fiqis},
    filtro::Busca,
    fmt, historico,
    modelo::Produto,
    versoes::{self, Versao, Visor},
};

const CAMINHO: &str = "/api/panorama/dados-op";
/// Resultados mostrados na busca de itens e na de tipo de volume.
const MAX_ITENS_BUSCA: usize = 60;
const MAX_VOLUMES_BUSCA: usize = 8;
/// Itens mostrados por registro na lista (o resto vira "+N").
const MAX_ITENS_CARTAO: usize = 8;
pub const NIVEIS: std::ops::RangeInclusive<u8> = 1..=6;

// ================================================================ dados ===

/// Um registro de dados p/ OP, como o servidor devolve.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct DadoOp {
    pub id: i64,
    pub produtos: Vec<i64>,
    pub criticidade: u8,
    #[serde(default)]
    pub checklist_criticidade: Option<i64>,
    #[serde(default)]
    pub checklist_setup: Option<i64>,
    #[serde(default)]
    pub fiqi: Option<i64>,
    pub tipo_volume: i64,
    pub qtd_volume: f64,
    #[serde(default)]
    pub atencoes: String,
    pub atualizado_em: String,
    #[serde(default)]
    pub atualizado_por: Option<String>,
    /// 1, 2, 3... (ver `versoes`).
    #[serde(default = "versoes::versao_padrao")]
    pub versao: u32,
}

/// O que se envia ao criar ou alterar.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Campos {
    pub produtos: Vec<i64>,
    pub criticidade: u8,
    pub checklist_criticidade: Option<i64>,
    pub checklist_setup: Option<i64>,
    pub fiqi: Option<i64>,
    pub tipo_volume: i64,
    pub qtd_volume: f64,
    pub atencoes: String,
}

pub fn listar() -> Result<Vec<DadoOp>> {
    Servidor::new()?.get(CAMINHO)
}

/// Cria (`id = None`) ou troca tudo do registro.
pub fn gravar(id: Option<i64>, c: &Campos) -> Result<()> {
    let srv = Servidor::new()?;
    match id {
        None => srv.enviar(Method::POST, CAMINHO, Some(c))?,
        Some(id) => srv.enviar(Method::PUT, &format!("{CAMINHO}/{id}"), Some(c))?,
    };
    Ok(())
}

pub fn excluir(id: i64) -> Result<()> {
    Servidor::new()?.enviar(Method::DELETE, &format!("{CAMINHO}/{id}"), None::<&()>)?;
    Ok(())
}

/// "COD — Descrição" do produto, ou "Produto 123" se não está nos dados coletados.
pub fn rotulo(produtos: Option<&HashMap<i64, Produto>>, cod: i64) -> String {
    match produtos.and_then(|p| p.get(&cod)) {
        Some(p) if !p.codigo_proprio.trim().is_empty() => format!("{} — {}", p.codigo_proprio.trim(), p.descricao),
        Some(p) => p.descricao.clone(),
        None => format!("Produto {cod}"),
    }
}

/// Texto do histórico para `dado_op_criado`, `dado_op_alterado` e `dado_op_excluido`.
pub fn descrever_mudanca(acao: &str, d: &Value, produtos: Option<&HashMap<i64, Produto>>) -> String {
    let verbo = match acao {
        "dado_op_criado" => "Criou",
        "dado_op_alterado" => "Alterou",
        _ => "Excluiu",
    };
    let itens: Vec<String> = d["produtos"].as_array().into_iter().flatten().filter_map(Value::as_i64).map(|c| rotulo(produtos, c)).collect();
    let itens = match itens.len() {
        0 => "?".to_string(),
        1..=3 => itens.join(", "),
        n => format!("{} e mais {}", itens[..3].join(", "), n - 3),
    };
    let crit = d["criticidade"].as_i64().map_or_else(String::new, |c| format!(" · criticidade {c}"));
    let vol = match (d["tipo_volume"].as_i64(), d["qtd_volume"].as_f64()) {
        (Some(v), Some(q)) => format!(" · {} por volume ({})", fmt::qtd(q), rotulo(produtos, v)),
        _ => String::new(),
    };
    let versao = d["versao"].as_u64().map_or_else(String::new, |v| format!(" · versão {}", versoes::rotulo(v as u32)));
    format!("{verbo} dados p/ OP de {itens}{crit}{vol}{versao}")
}

// =============================================================== estado ===

/// Subtelas da aba Qualidade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Sub {
    #[default]
    DadosOp,
    Checklists,
    /// FIQI - Ficha Inspeção Qualidade Individual.
    Fiqi,
}

/// Subsubtela "Criar Dado OP" / "Editar Dado OP".
#[derive(Default)]
pub struct Formulario {
    /// `None` = registro novo.
    id: Option<i64>,
    /// Versão do registro que está sendo editado.
    versao: u32,
    /// Na ordem em que foram escolhidos.
    itens: Vec<i64>,
    busca_item: String,
    criticidade: Option<u8>,
    checklist_criticidade: Option<i64>,
    checklist_setup: Option<i64>,
    fiqi: Option<i64>,
    tipo_volume: Option<i64>,
    busca_volume: String,
    qtd_volume: String,
    atencoes: text_editor::Content,
    erro: Option<String>,
}

impl Formulario {
    fn de(d: &DadoOp) -> Self {
        Self {
            id: Some(d.id),
            versao: d.versao,
            itens: d.produtos.clone(),
            criticidade: Some(d.criticidade),
            checklist_criticidade: d.checklist_criticidade,
            checklist_setup: d.checklist_setup,
            fiqi: d.fiqi,
            tipo_volume: Some(d.tipo_volume),
            qtd_volume: fmt::qtd(d.qtd_volume),
            atencoes: text_editor::Content::with_text(&d.atencoes),
            ..Self::default()
        }
    }

    /// Os campos para enviar, ou o que falta preencher.
    fn campos(&self) -> Result<Campos, &'static str> {
        if self.itens.is_empty() {
            return Err("Escolha pelo menos um item.");
        }
        let criticidade = self.criticidade.ok_or("Escolha o nível de criticidade.")?;
        let tipo_volume = self.tipo_volume.ok_or("Escolha o tipo de volume.")?;
        let qtd_volume = fmt::ler_qtd(&self.qtd_volume).ok_or("Digite a quantidade por volume (maior que zero).")?;
        Ok(Campos {
            produtos: self.itens.clone(),
            criticidade,
            checklist_criticidade: self.checklist_criticidade,
            checklist_setup: self.checklist_setup,
            fiqi: self.fiqi,
            tipo_volume,
            qtd_volume,
            atencoes: self.atencoes.text().trim().to_string(),
        })
    }
}

#[derive(Default)]
pub struct Qualidade {
    sub: Sub,
    checklists: Checklists,
    /// Subtela "FIQI".
    fiqis: Fiqis,
    lista: Vec<DadoOp>,
    carregado: bool,
    erro: Option<String>,
    busca: String,
    form: Option<Formulario>,
    /// Subsubtela "Versões" de um registro.
    versoes: Option<Visor<DadoOp>>,
    /// Registro com a exclusão pedida (o segundo clique confirma).
    excluir: Option<i64>,
    gravando: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Sub(Sub),
    /// Subtela "CheckLists Inspeção Qualidade".
    Checklist(checklists::Msg),
    /// Subtela "FIQI".
    Fiqi(fiqi::Msg),
    /// Dados p/ OP (só eles).
    Lista(Result<Vec<DadoOp>, String>),
    Atualizar,
    Busca(String),
    Novo,
    Editar(i64),
    Voltar,
    /// Abre as versões do registro.
    Versoes(i64),
    VersoesLidas(Result<Vec<Versao<DadoOp>>, String>),
    VersaoEscolhida(usize),
    FecharVersoes,
    BuscaItem(String),
    AdicionarItem(i64),
    RemoverItem(i64),
    Criticidade(u8),
    ChecklistCriticidade(Option<i64>),
    ChecklistSetup(Option<i64>),
    /// FIQI escolhida no formulário de Dados P/ OP.
    FiqiDoRegistro(Option<i64>),
    BuscaVolume(String),
    TipoVolume(Option<i64>),
    QtdVolume(String),
    Atencoes(text_editor::Action),
    Salvar,
    /// Pede (ou cancela, com `None`) a exclusão.
    Excluir(Option<i64>),
    ConfirmarExcluir(i64),
    Gravado(Result<(), String>),
}

/// Roda `f` fora da interface; o erro do servidor vem só com a mensagem dele.
pub(crate) fn em_segundo_plano<T: Send + 'static, M: Send + 'static>(
    f: impl FnOnce() -> Result<T> + Send + 'static,
    msg: fn(Result<T, String>) -> M,
) -> Task<M> {
    let (tx, rx) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let r = f().map_err(|e| match e.downcast_ref::<ErroHttp>() {
            Some(h) => h.msg.clone(),
            None => format!("{e:#}"),
        });
        let _ = tx.send(r);
    });
    Task::perform(rx, move |r| msg(r.unwrap_or_else(|_| Err("a tarefa foi interrompida".into()))))
}

/// Relê tudo da aba (ao abrir).
pub fn carregar() -> Task<Msg> {
    Task::batch([carregar_dados_op(), carregar_checklists(), carregar_fiqi()])
}

pub fn carregar_dados_op() -> Task<Msg> {
    em_segundo_plano(listar, Msg::Lista)
}

pub fn carregar_checklists() -> Task<Msg> {
    checklists::carregar().map(Msg::Checklist)
}

pub fn carregar_fiqi() -> Task<Msg> {
    fiqi::carregar().map(Msg::Fiqi)
}

/// Melhores produtos para a busca (mais parecidos primeiro), sem os de `fora`.
pub(crate) fn buscar<'a>(produtos: &'a HashMap<i64, Produto>, texto: &str, max: usize, fora: impl Fn(i64) -> bool) -> Vec<&'a Produto> {
    let busca = Busca::nova(texto);
    if busca.vazia() {
        return Vec::new();
    }
    let mut achados: Vec<(i64, &Produto)> = produtos
        .values()
        .filter(|p| !fora(p.codigo))
        .filter_map(|p| busca.nota([p.codigo_proprio.as_str(), p.descricao.as_str()]).map(|n| (n, p)))
        .collect();
    achados.sort_by(|(na, a), (nb, b)| nb.cmp(na).then_with(|| a.descricao.cmp(&b.descricao)));
    achados.into_iter().take(max).map(|(_, p)| p).collect()
}

/// Opção dos seletores de checklist do formulário (`id = None` = nenhuma).
#[derive(Debug, Clone, PartialEq)]
struct OpcaoChecklist {
    id: Option<i64>,
    nome: String,
}

impl std::fmt::Display for OpcaoChecklist {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.nome)
    }
}

/// Lista de escolha com "Nenhuma" e as `opcoes` (id, nome). A escolhida que não está na
/// lista (ex.: ainda carregando) aparece com `nome_de`; sem opções, mostra `aviso`.
fn seletor<'a>(
    opcoes: Vec<(i64, String)>,
    escolhida: Option<i64>,
    nome_de: impl Fn(i64) -> String,
    aviso: &'static str,
    msg: fn(Option<i64>) -> Msg,
) -> Element<'a, Msg> {
    let vazia = opcoes.is_empty();
    let mut lista = vec![OpcaoChecklist { id: None, nome: "Nenhuma".into() }];
    lista.extend(opcoes.into_iter().map(|(id, nome)| OpcaoChecklist { id: Some(id), nome }));
    let atual = match escolhida {
        None => lista[0].clone(),
        Some(id) => lista.iter().find(|o| o.id == Some(id)).cloned().unwrap_or_else(|| OpcaoChecklist { id: Some(id), nome: nome_de(id) }),
    };
    let mut col = column![
        pick_list(lista, Some(atual), move |o: OpcaoChecklist| msg(o.id))
            .text_size(fontes::tamanho(Tipo::Campos, 13))
            .font(fontes::fonte(Tipo::Campos))
            .width(320)
    ]
    .spacing(4);
    if vazia {
        col = col.push(text(aviso).fonte(Tipo::Pequeno, 12).style(text::secondary));
    }
    col.into()
}

impl Qualidade {
    /// Nome da checklist, ou "CheckList N" se ela não está na lista carregada.
    fn nome_checklist(&self, id: i64) -> String {
        self.checklists.lista().iter().find(|c| c.id == id).map_or_else(|| format!("CheckList {id}"), |c| c.nome.clone())
    }

    /// Nome da FIQI, ou "FIQI N" se ela não está na lista carregada.
    fn nome_fiqi(&self, id: i64) -> String {
        self.fiqis.lista().iter().find(|f| f.id == id).map_or_else(|| format!("FIQI {id}"), |f| f.nome.clone())
    }

    /// Seletor de checklist: "Nenhuma" e as checklists criadas.
    fn seletor_checklist<'a>(&self, escolhida: Option<i64>, msg: fn(Option<i64>) -> Msg) -> Element<'a, Msg> {
        let opcoes = self.checklists.lista().iter().map(|c| (c.id, c.nome.clone())).collect();
        let aviso = "Nenhuma checklist criada (subtela \"CheckLists Inspeção Qualidade\").";
        seletor(opcoes, escolhida, |id| self.nome_checklist(id), aviso, msg)
    }

    /// Seletor de FIQI: "Nenhuma" e as FIQI criadas.
    fn seletor_fiqi<'a>(&self, escolhida: Option<i64>) -> Element<'a, Msg> {
        let opcoes = self.fiqis.lista().iter().map(|f| (f.id, f.nome.clone())).collect();
        let aviso = "Nenhuma FIQI criada (subtela \"FIQI - Ficha Inspeção Qualidade Individual\").";
        seletor(opcoes, escolhida, |id| self.nome_fiqi(id), aviso, Msg::FiqiDoRegistro)
    }

    /// Registro em que o produto já está, se houver.
    fn registro_do(&self, cod: i64) -> Option<i64> {
        self.lista.iter().find(|d| d.produtos.contains(&cod)).map(|d| d.id)
    }

    /// Subtela e buscas, guardadas na sessão deste computador: (subtela, busca, busca das checklists).
    pub fn sessao(&self) -> (Sub, String, String) {
        (self.sub, self.busca.clone(), self.checklists.busca().to_string())
    }

    /// Ctrl+V no programa: cola na FIQI em edição, se a subtela FIQI estiver aberta.
    pub fn colar(&mut self) -> Task<Msg> {
        if self.sub != Sub::Fiqi {
            return Task::none();
        }
        self.fiqis.update(fiqi::Msg::Colar { pelo_botao: false }).map(Msg::Fiqi)
    }

    pub fn restaurar_sessao(&mut self, sub: Sub, busca: String, busca_checklists: String) {
        self.sub = sub;
        self.busca = busca;
        self.checklists.definir_busca(busca_checklists);
    }

    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Sub(s) => self.sub = s,
            Msg::Checklist(m) => return self.checklists.update(m).map(Msg::Checklist),
            Msg::Fiqi(m) => return self.fiqis.update(m).map(Msg::Fiqi),
            Msg::Lista(Ok(lista)) => {
                self.lista = lista;
                self.carregado = true;
                self.erro = None;
            }
            Msg::Lista(Err(e)) => self.erro = Some(format!("Não consegui ler os dados p/ OP: {e}")),
            Msg::Atualizar => return carregar_dados_op(),
            Msg::Busca(s) => self.busca = s,
            Msg::Novo => self.form = Some(Formulario::default()),
            Msg::Editar(id) => self.form = self.lista.iter().find(|d| d.id == id).map(Formulario::de),
            Msg::Voltar => self.form = None,
            Msg::Versoes(id) => {
                self.versoes = Some(Visor::novo(id));
                return em_segundo_plano(move || versoes::listar(&format!("{CAMINHO}/{id}")), Msg::VersoesLidas);
            }
            Msg::VersoesLidas(r) => {
                if let Some(v) = &mut self.versoes {
                    v.carregou(r);
                }
            }
            Msg::VersaoEscolhida(p) => {
                if let Some(v) = &mut self.versoes {
                    v.escolher(p);
                }
            }
            Msg::FecharVersoes => self.versoes = None,
            Msg::Excluir(pedido) => self.excluir = pedido,
            Msg::ConfirmarExcluir(id) => {
                self.excluir = None;
                self.gravando = true;
                return em_segundo_plano(move || excluir(id), Msg::Gravado);
            }
            Msg::Gravado(r) => {
                self.gravando = false;
                match r {
                    Ok(()) => self.form = None,
                    Err(e) => match &mut self.form {
                        Some(f) => f.erro = Some(e),
                        None => self.erro = Some(e),
                    },
                }
                return carregar_dados_op();
            }
            msg => {
                let Some(f) = &mut self.form else { return Task::none() };
                match msg {
                    Msg::BuscaItem(s) => f.busca_item = s,
                    Msg::AdicionarItem(cod) => {
                        if !f.itens.contains(&cod) {
                            f.itens.push(cod);
                        }
                    }
                    Msg::RemoverItem(cod) => f.itens.retain(|&c| c != cod),
                    Msg::Criticidade(n) => f.criticidade = Some(n),
                    Msg::ChecklistCriticidade(c) => f.checklist_criticidade = c,
                    Msg::ChecklistSetup(c) => f.checklist_setup = c,
                    Msg::FiqiDoRegistro(c) => f.fiqi = c,
                    Msg::BuscaVolume(s) => f.busca_volume = s,
                    Msg::TipoVolume(v) => {
                        f.tipo_volume = v;
                        f.busca_volume.clear();
                    }
                    Msg::QtdVolume(s) => f.qtd_volume = s,
                    Msg::Atencoes(a) => f.atencoes.perform(a),
                    Msg::Salvar => match f.campos() {
                        Ok(c) => {
                            f.erro = None;
                            self.gravando = true;
                            let id = f.id;
                            return em_segundo_plano(move || gravar(id, &c), Msg::Gravado);
                        }
                        Err(e) => f.erro = Some(e.to_string()),
                    },
                    _ => {}
                }
            }
        }
        Task::none()
    }

    // ============================================================= view ===

    pub fn view<'a>(&'a self, produtos: Option<&'a HashMap<i64, Produto>>) -> Element<'a, Msg> {
        let estilo = |s: Sub| if self.sub == s { button::secondary } else { button::text };
        let subs = row![
            button(text("Dados P/ OP").fonte(Tipo::Abas, 13)).padding([4, 12]).style(estilo(Sub::DadosOp)).on_press(Msg::Sub(Sub::DadosOp)),
            button(text("CheckLists Inspeção Qualidade").fonte(Tipo::Abas, 13))
                .padding([4, 12])
                .style(estilo(Sub::Checklists))
                .on_press(Msg::Sub(Sub::Checklists)),
            button(text("FIQI - Ficha Inspeção Qualidade Individual").fonte(Tipo::Abas, 13))
                .padding([4, 12])
                .style(estilo(Sub::Fiqi))
                .on_press(Msg::Sub(Sub::Fiqi)),
        ]
        .spacing(4);
        let corpo = match (self.sub, &self.versoes, &self.form) {
            (Sub::DadosOp, Some(v), _) => v.view(
                format!("Versões dos Dados OP #{}", v.id),
                Msg::FecharVersoes,
                Msg::VersaoEscolhida,
                |d| self.view_detalhes(d, produtos, usize::MAX),
            ),
            (Sub::DadosOp, None, Some(f)) => self.view_form(f, produtos),
            (Sub::DadosOp, None, None) => self.view_lista(produtos),
            (Sub::Checklists, ..) => self.checklists.view().map(Msg::Checklist),
            (Sub::Fiqi, ..) => self.fiqis.view(produtos).map(Msg::Fiqi),
        };
        column![subs, corpo].spacing(12).into()
    }

    fn view_lista<'a>(&'a self, produtos: Option<&'a HashMap<i64, Produto>>) -> Element<'a, Msg> {
        let mut col = column![
            row![
                text("Dados P/ OP").fonte_negrito(Tipo::Titulos, 15),
                text_input("Buscar item...", &self.busca).on_input(Msg::Busca).fonte(Tipo::Campos, 13).width(320),
                space::horizontal(),
                button(text("Atualizar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::secondary).on_press(Msg::Atualizar),
                button(text("Criar Dado OP").fonte(Tipo::Botoes, 13)).padding([4, 12]).style(button::primary).on_press(Msg::Novo),
            ]
            .spacing(10)
            .align_y(Center),
            text(
                "Criticidade, tipo de volume, quantidade por volume e atenções das OPs de cada item. \
                 Um registro pode valer para vários itens; cada item fica em um registro só."
            )
            .fonte(Tipo::Pequeno, 12)
            .style(text::secondary),
        ]
        .spacing(8);
        if let Some(e) = &self.erro {
            col = col.push(text(e.as_str()).fonte(Tipo::Comum, 13).style(text::danger));
        }
        if produtos.is_none() {
            col = col.push(
                text("Sem dados do eGestor: os itens aparecem só pelo código. Clique em \"Atualizar do eGestor\".")
                    .fonte(Tipo::Pequeno, 12)
                    .style(text::warning),
            );
        }
        if !self.carregado {
            return col.push(text("Carregando...").fonte(Tipo::Comum, 13).style(text::secondary)).into();
        }
        if self.lista.is_empty() {
            return col
                .push(
                    container(
                        column![
                            text("Nenhum dado p/ OP criado ainda.").fonte(Tipo::Subtitulos, 14),
                            button(text("Criar Dado OP").fonte(Tipo::Botoes, 13)).style(button::primary).on_press(Msg::Novo),
                        ]
                        .spacing(10)
                        .align_x(Center),
                    )
                    .center_x(Fill)
                    .padding(30),
                )
                .into();
        }

        let busca = Busca::nova(&self.busca);
        let mut cartoes = column![].spacing(8);
        let mut algum = false;
        for d in &self.lista {
            let nomes: Vec<String> = d.produtos.iter().map(|&c| rotulo(produtos, c)).collect();
            if busca.nota(nomes.iter().map(String::as_str)).is_none() {
                continue;
            }
            algum = true;
            cartoes = cartoes.push(self.view_cartao(d, produtos));
        }
        if !algum {
            cartoes = cartoes.push(text("Nenhum registro com esse item.").fonte(Tipo::Comum, 13).style(text::secondary));
        }
        col.push(scrollable(cartoes.padding(iced::Padding::ZERO.right(16))).height(Fill)).into()
    }

    fn view_cartao<'a>(&'a self, d: &'a DadoOp, produtos: Option<&HashMap<i64, Produto>>) -> Element<'a, Msg> {
        let id = d.id;
        let livre = !self.gravando;
        let acoes = if self.excluir == Some(id) {
            row![
                text("Excluir este registro?").fonte(Tipo::Pequeno, 12),
                button(text("Confirmar exclusão").fonte(Tipo::Botoes, 12))
                    .padding([4, 10])
                    .style(button::danger)
                    .on_press_maybe(livre.then_some(Msg::ConfirmarExcluir(id))),
                button(text("Cancelar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Excluir(None)),
            ]
        } else {
            row![
                button(text("Editar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::secondary).on_press(Msg::Editar(id)),
                button(text("Versões").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Versoes(id)),
                button(text("Excluir").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Excluir(Some(id))),
            ]
        }
        .spacing(6)
        .align_y(Center);

        let topo = row![
            container(text(format!("Versão {}", versoes::rotulo(d.versao))).fonte(Tipo::Pequeno, 12)).padding([2, 8]).style(container::bordered_box),
            space::horizontal(),
            acoes,
        ]
        .spacing(10)
        .align_y(Center);
        let quem = d.atualizado_por.as_deref().map_or_else(String::new, |u| format!(" por {u}"));
        let col = column![
            topo,
            self.view_detalhes(d, produtos, MAX_ITENS_CARTAO),
            text(format!("Atualizado em {}{quem}", historico::hora_local(&d.atualizado_em))).fonte(Tipo::Notas, 11).style(text::secondary),
        ]
        .spacing(6);
        container(col).padding([10, 12]).width(Fill).style(container::rounded_box).into()
    }

    /// O conteúdo do registro, só para ler (no cartão e nas versões). Mostra até `max_itens` itens.
    fn view_detalhes<'a>(&self, d: &'a DadoOp, produtos: Option<&HashMap<i64, Produto>>, max_itens: usize) -> Element<'a, Msg> {
        let n = d.produtos.len();
        let topo = row![
            container(text(format!("Criticidade {}", d.criticidade)).fonte_negrito(Tipo::Comum, 13)).padding([2, 10]).style(container::bordered_box),
            text(if n == 1 { "1 item".to_string() } else { format!("{n} itens") }).fonte(Tipo::Comum, 13).style(text::secondary),
        ]
        .spacing(10)
        .align_y(Center);

        let mut itens = Column::new().spacing(2);
        for &cod in d.produtos.iter().take(max_itens) {
            itens = itens.push(text(rotulo(produtos, cod)).fonte(Tipo::Comum, 13));
        }
        if n > max_itens {
            itens = itens.push(text(format!("+ {} itens", n - max_itens)).fonte(Tipo::Pequeno, 12).style(text::secondary));
        }

        let volume = text(format!("Volume: {} · {} por volume", rotulo(produtos, d.tipo_volume), fmt::qtd(d.qtd_volume))).fonte(Tipo::Comum, 13);
        let nome = |c: Option<i64>| c.map_or_else(|| "nenhuma".to_string(), |id| self.nome_checklist(id));
        let checklists =
            text(format!("CheckList Criticidade: {} · CheckList Setup: {}", nome(d.checklist_criticidade), nome(d.checklist_setup))).fonte(Tipo::Comum, 13);
        let fiqi = text(format!("FIQI: {}", d.fiqi.map_or_else(|| "nenhuma".to_string(), |id| self.nome_fiqi(id)))).fonte(Tipo::Comum, 13);
        let mut col = column![topo, itens, volume, checklists, fiqi].spacing(6);
        if !d.atencoes.is_empty() {
            col = col.push(column![text("Atenções").fonte_negrito(Tipo::Pequeno, 12), text(d.atencoes.as_str()).fonte(Tipo::Comum, 13)].spacing(2));
        }
        col.into()
    }

    fn view_form<'a>(&'a self, f: &'a Formulario, produtos: Option<&'a HashMap<i64, Produto>>) -> Element<'a, Msg> {
        let titulo = row![
            button(text("← Voltar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Voltar),
            text(if f.id.is_some() { "Editar Dado OP" } else { "Criar Dado OP" }).fonte_negrito(Tipo::Titulos, 16),
            text(match f.id {
                Some(_) => format!("versão {} · salvar com alterações cria a {}", versoes::rotulo(f.versao), versoes::rotulo(f.versao + 1)),
                None => "será a versão 1.0".to_string(),
            })
            .fonte(Tipo::Pequeno, 12)
            .style(text::secondary),
        ]
        .spacing(10)
        .align_y(Center);

        // ---- Itens
        let mut escolhidos = Column::new().spacing(4);
        if f.itens.is_empty() {
            escolhidos = escolhidos.push(text("Nenhum item escolhido.").fonte(Tipo::Pequeno, 12).style(text::secondary));
        }
        for &cod in &f.itens {
            escolhidos = escolhidos.push(
                row![
                    text(rotulo(produtos, cod)).fonte(Tipo::Comum, 13).width(Fill),
                    button(text("Tirar").fonte(Tipo::Botoes, 11)).padding([2, 8]).style(button::text).on_press(Msg::RemoverItem(cod)),
                ]
                .spacing(6)
                .align_y(Center),
            );
        }
        let mut resultados = Column::new().spacing(2);
        match produtos {
            None => resultados = resultados.push(text("Sem dados do eGestor para buscar itens.").fonte(Tipo::Pequeno, 12).style(text::warning)),
            Some(p) if !f.busca_item.trim().is_empty() => {
                let achados = buscar(p, &f.busca_item, MAX_ITENS_BUSCA, |c| f.itens.contains(&c));
                if achados.is_empty() {
                    resultados = resultados.push(text("Nenhum item encontrado.").fonte(Tipo::Pequeno, 12).style(text::secondary));
                }
                for prod in achados {
                    let cod = prod.codigo;
                    let outro = self.registro_do(cod).filter(|&id| Some(id) != f.id);
                    let mut linha = row![text(rotulo(produtos, cod)).fonte(Tipo::Comum, 13).width(Fill)].spacing(6).align_y(Center);
                    if outro.is_some() {
                        linha = linha.push(text("já tem dados p/ OP").fonte(Tipo::Notas, 11).style(text::secondary));
                    }
                    resultados = resultados.push(
                        button(linha)
                            .width(Fill)
                            .padding([3, 8])
                            .style(button::text)
                            .on_press_maybe(outro.is_none().then_some(Msg::AdicionarItem(cod))),
                    );
                }
            }
            Some(_) => resultados = resultados.push(text("Digite para buscar e clique no item para adicionar.").fonte(Tipo::Pequeno, 12).style(text::secondary)),
        }
        let col_itens = column![
            text(format!("Itens ({})", f.itens.len())).fonte_negrito(Tipo::Subtitulos, 14),
            text("Todos os itens escolhidos recebem os mesmos dados.").fonte(Tipo::Pequeno, 12).style(text::secondary),
            container(scrollable(escolhidos.padding(iced::Padding::ZERO.right(16))).height(FillPortion(2)))
                .padding(8)
                .style(container::bordered_box),
            text_input("Buscar item por código ou descrição...", &f.busca_item).on_input(Msg::BuscaItem).fonte(Tipo::Campos, 13),
            scrollable(resultados.padding(iced::Padding::ZERO.right(16))).height(FillPortion(3)),
        ]
        .spacing(8)
        .width(FillPortion(3));

        // ---- Dados
        let mut niveis = row![].spacing(6);
        for n in NIVEIS {
            let estilo = if f.criticidade == Some(n) { button::primary } else { button::secondary };
            niveis = niveis.push(button(text(n.to_string()).fonte_negrito(Tipo::Botoes, 15)).padding([6, 16]).style(estilo).on_press(Msg::Criticidade(n)));
        }

        let mut volume = Column::new().spacing(4);
        match f.tipo_volume {
            Some(v) => {
                volume = volume.push(
                    row![
                        text(rotulo(produtos, v)).fonte(Tipo::Comum, 13).width(Fill),
                        button(text("Trocar").fonte(Tipo::Botoes, 11)).padding([2, 8]).style(button::text).on_press(Msg::TipoVolume(None)),
                    ]
                    .spacing(6)
                    .align_y(Center),
                );
            }
            None => {
                volume = volume.push(text_input("Buscar produto do volume...", &f.busca_volume).on_input(Msg::BuscaVolume).fonte(Tipo::Campos, 13));
                if let Some(p) = produtos {
                    for prod in buscar(p, &f.busca_volume, MAX_VOLUMES_BUSCA, |_| false) {
                        volume = volume.push(
                            button(text(rotulo(produtos, prod.codigo)).fonte(Tipo::Botoes, 13))
                                .width(Fill)
                                .padding([3, 8])
                                .style(button::text)
                                .on_press(Msg::TipoVolume(Some(prod.codigo))),
                        );
                    }
                }
            }
        }

        let campo = |rotulo: &'a str, conteudo: Element<'a, Msg>| column![text(rotulo).fonte_negrito(Tipo::Comum, 13), conteudo].spacing(4);
        let mut dados = column![
            column![
                campo("1 · Nível de criticidade", niveis.into()),
                campo("CheckList Criticidade", self.seletor_checklist(f.checklist_criticidade, Msg::ChecklistCriticidade)),
            ]
            .spacing(10),
            campo("2 · CheckList Setup", self.seletor_checklist(f.checklist_setup, Msg::ChecklistSetup)),
            campo("FIQI - Ficha Inspeção Qualidade Individual", self.seletor_fiqi(f.fiqi)),
            campo("3 · Tipo de volume", volume.into()),
            campo(
                "4 · Quantidade por volume",
                text_input("Ex.: 50", &f.qtd_volume).on_input(Msg::QtdVolume).on_submit(Msg::Salvar).fonte(Tipo::Campos, 13).width(160).into(),
            ),
            campo(
                "5 · Atenções",
                text_editor(&f.atencoes).placeholder("Cuidados para a produção destes itens...").on_action(Msg::Atencoes).fonte(Tipo::Campos, 13).height(140).into(),
            ),
        ]
        .spacing(14);
        if let Some(e) = &f.erro {
            dados = dados.push(text(e.as_str()).fonte(Tipo::Comum, 13).style(text::danger));
        }
        dados = dados.push(
            row![
                button(text(if self.gravando { "Salvando..." } else { "Salvar" }).fonte(Tipo::Botoes, 13))
                    .padding([6, 16])
                    .style(button::primary)
                    .on_press_maybe((!self.gravando).then_some(Msg::Salvar)),
                button(text("Cancelar").fonte(Tipo::Botoes, 13)).padding([6, 16]).style(button::text).on_press(Msg::Voltar),
            ]
            .spacing(8),
        );
        let dados = scrollable(dados.padding(iced::Padding::ZERO.right(16))).width(FillPortion(2)).height(Fill);

        column![titulo, row![col_itens, dados].spacing(24).height(Fill)].spacing(12).into()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_o_registro_do_servidor() {
        let d: DadoOp = serde_json::from_value(json!({
            "id": 4, "produtos": [10, 11], "criticidade": 3, "tipo_volume": 99, "qtd_volume": 50.0,
            "atencoes": "Rebarba", "criado_em": "2026-12-03T12:00:00Z", "atualizado_em": "2026-12-03T12:00:00Z",
            "atualizado_por": null
        }))
        .unwrap();
        assert_eq!((d.id, d.produtos.len(), d.criticidade, d.tipo_volume), (4, 2, 3, 99));
    }

    #[test]
    fn formulario_confere_os_campos() {
        let mut f = Formulario::default();
        assert!(f.campos().is_err());
        f.itens = vec![10];
        f.criticidade = Some(2);
        f.tipo_volume = Some(99);
        f.qtd_volume = "abc".into();
        assert!(f.campos().is_err());
        f.qtd_volume = "1.000".into();
        let c = f.campos().unwrap();
        assert_eq!((c.qtd_volume, c.criticidade, c.atencoes.as_str()), (1000.0, 2, ""));
    }

    #[test]
    fn descreve_no_historico() {
        let d = json!({"produtos": [1, 2], "criticidade": 5, "tipo_volume": 9, "qtd_volume": 20.0});
        assert_eq!(
            descrever_mudanca("dado_op_criado", &d, None),
            "Criou dados p/ OP de Produto 1, Produto 2 · criticidade 5 · 20 por volume (Produto 9)"
        );
    }
}
