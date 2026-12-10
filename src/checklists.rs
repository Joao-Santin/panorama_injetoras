//! Subtela "CheckLists Inspeção Qualidade" da aba Qualidade
//! (`/api/panorama/checklists` no servidor).
//!
//! Base de modelos de checklist para atividades diferentes (setup de máquina,
//! qualidade da peça...). Cada checklist tem nome, descrição, os níveis de
//! criticidade (Dados P/ OP) em que é chamada e os itens; cada item tem uma
//! descrição e as opções de resposta (ex.: Sim, Não, Não aplica). O `id` de um
//! item não muda quando a checklist é editada: as respostas apontam para ele.

use anyhow::Result;
use iced::{
    Alignment::Center,
    Element,
    Length::{Fill, FillPortion},
    Task,
    widget::{Column, button, column, container, operation, row, scrollable, space, text, text_editor, text_input},
};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    api::Servidor,
    filtro::Busca,
    historico,
    fontes::{ComFonte, Tipo},
    qualidade::{NIVEIS, em_segundo_plano},
    versoes::{self, Versao, Visor},
};

const CAMINHO: &str = "/api/panorama/checklists";
/// Itens mostrados no resumo de cada checklist na lista (o resto vira "+N").
const MAX_ITENS_CARTAO: usize = 5;

/// Conjuntos prontos de opções de resposta.
pub const MODELOS_OPCOES: [&[&str]; 4] = [
    &["Sim", "Não", "Não aplica"],
    &["OK", "NOK", "Não aplica"],
    &["Conforme", "Não conforme", "Não aplica"],
    &["Aprovado", "Reprovado"],
];

// ================================================================ dados ===

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub id: i64,
    pub descricao: String,
    pub opcoes: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Checklist {
    pub id: i64,
    pub nome: String,
    #[serde(default)]
    pub descricao: String,
    #[serde(default)]
    pub criticidades: Vec<u8>,
    pub itens: Vec<Item>,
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
    pub nome: String,
    pub descricao: String,
    pub criticidades: Vec<u8>,
    pub itens: Vec<Item>,
}

pub fn listar() -> Result<Vec<Checklist>> {
    Servidor::new()?.get(CAMINHO)
}

/// Cria (`id = None`) ou troca tudo da checklist.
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

/// "3, 4 e 5".
fn lista_niveis(n: &[u8]) -> String {
    let t: Vec<String> = n.iter().map(u8::to_string).collect();
    match t.split_last() {
        None => String::new(),
        Some((ultimo, [])) => ultimo.clone(),
        Some((ultimo, resto)) => format!("{} e {ultimo}", resto.join(", ")),
    }
}

/// Texto do histórico para `checklist_criada`, `checklist_alterada` e `checklist_excluida`.
pub fn descrever_mudanca(acao: &str, d: &Value) -> String {
    let verbo = match acao {
        "checklist_criada" => "Criou",
        "checklist_alterada" => "Alterou",
        _ => "Excluiu",
    };
    let itens = match d["itens"].as_u64() {
        Some(1) => " (1 item)".to_string(),
        Some(n) => format!(" ({n} itens)"),
        None => String::new(),
    };
    let versao = d["versao"].as_u64().map_or_else(String::new, |v| format!(" · versão {}", versoes::rotulo(v as u32)));
    format!("{verbo} a checklist \"{}\"{itens}{versao}", d["nome"].as_str().unwrap_or("?"))
}

// =============================================================== estado ===

struct ItemForm {
    id: i64,
    descricao: String,
    opcoes: Vec<String>,
    /// Opção sendo digitada.
    nova: String,
}

impl ItemForm {
    fn novo(id: i64) -> Self {
        Self { id, descricao: String::new(), opcoes: MODELOS_OPCOES[0].iter().map(|o| o.to_string()).collect(), nova: String::new() }
    }
}

fn id_descricao(item: i64) -> String {
    format!("checklist_item_{item}")
}

/// Subsubtela "Criar CheckList" / "Editar CheckList".
#[derive(Default)]
struct Formulario {
    /// `None` = checklist nova.
    id: Option<i64>,
    /// Versão da checklist que está sendo editada.
    versao: u32,
    nome: String,
    descricao: text_editor::Content,
    criticidades: Vec<u8>,
    itens: Vec<ItemForm>,
    erro: Option<String>,
}

impl Formulario {
    fn de(c: &Checklist) -> Self {
        Self {
            id: Some(c.id),
            versao: c.versao,
            nome: c.nome.clone(),
            descricao: text_editor::Content::with_text(&c.descricao),
            criticidades: c.criticidades.clone(),
            itens: c
                .itens
                .iter()
                .map(|i| ItemForm { id: i.id, descricao: i.descricao.clone(), opcoes: i.opcoes.clone(), nova: String::new() })
                .collect(),
            erro: None,
        }
    }

    fn proximo_id(&self) -> i64 {
        self.itens.iter().map(|i| i.id).max().unwrap_or(0) + 1
    }

    fn item(&mut self, id: i64) -> Option<&mut ItemForm> {
        self.itens.iter_mut().find(|i| i.id == id)
    }

    /// Os campos para enviar, ou o que falta preencher.
    fn campos(&self) -> Result<Campos, String> {
        let nome = self.nome.trim();
        if nome.is_empty() {
            return Err("Dê um nome à checklist.".into());
        }
        if self.itens.is_empty() {
            return Err("Adicione pelo menos um item.".into());
        }
        let mut itens = Vec::with_capacity(self.itens.len());
        for (n, i) in self.itens.iter().enumerate() {
            let descricao = i.descricao.trim();
            if descricao.is_empty() {
                return Err(format!("Preencha a descrição do item {}.", n + 1));
            }
            if i.opcoes.is_empty() {
                return Err(format!("O item {} precisa de pelo menos uma opção de resposta.", n + 1));
            }
            itens.push(Item { id: i.id, descricao: descricao.to_string(), opcoes: i.opcoes.clone() });
        }
        let mut criticidades = self.criticidades.clone();
        criticidades.sort_unstable();
        Ok(Campos { nome: nome.to_string(), descricao: self.descricao.text().trim().to_string(), criticidades, itens })
    }
}

#[derive(Default)]
pub struct Checklists {
    lista: Vec<Checklist>,
    carregado: bool,
    erro: Option<String>,
    busca: String,
    form: Option<Formulario>,
    /// Subsubtela "Versões" de uma checklist.
    versoes: Option<Visor<Checklist>>,
    /// Checklist com a exclusão pedida (o segundo clique confirma).
    excluir: Option<i64>,
    gravando: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Lista(Result<Vec<Checklist>, String>),
    Atualizar,
    Busca(String),
    Novo,
    Editar(i64),
    /// Abre uma checklist nova com tudo o que esta tem (para usar de base).
    Duplicar(i64),
    Voltar,
    /// Abre as versões da checklist.
    Versoes(i64),
    VersoesLidas(Result<Vec<Versao<Checklist>>, String>),
    VersaoEscolhida(usize),
    FecharVersoes,
    Nome(String),
    Descricao(text_editor::Action),
    Criticidade(u8),
    AdicionarItem,
    ItemDescricao(i64, String),
    ItemNovaOpcao(i64, String),
    ItemAdicionarOpcao(i64),
    ItemRemoverOpcao(i64, usize),
    /// Troca as opções do item por um dos `MODELOS_OPCOES`.
    ItemModelo(i64, usize),
    /// Sobe (`true`) ou desce o item.
    ItemMover(i64, bool),
    ItemRemover(i64),
    Salvar,
    Excluir(Option<i64>),
    ConfirmarExcluir(i64),
    Gravado(Result<(), String>),
}

pub fn carregar() -> Task<Msg> {
    em_segundo_plano(listar, Msg::Lista)
}

impl Checklists {
    /// As checklists criadas (vazia até carregar).
    pub fn lista(&self) -> &[Checklist] {
        &self.lista
    }

    /// Texto da busca (guardado na sessão deste computador).
    pub fn busca(&self) -> &str {
        &self.busca
    }

    pub fn definir_busca(&mut self, busca: String) {
        self.busca = busca;
    }

    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Lista(Ok(lista)) => {
                self.lista = lista;
                self.carregado = true;
                self.erro = None;
            }
            Msg::Lista(Err(e)) => self.erro = Some(format!("Não consegui ler as checklists: {e}")),
            Msg::Atualizar => return carregar(),
            Msg::Busca(s) => self.busca = s,
            Msg::Novo => {
                let mut f = Formulario::default();
                f.itens.push(ItemForm::novo(1));
                self.form = Some(f);
            }
            Msg::Editar(id) => self.form = self.lista.iter().find(|c| c.id == id).map(Formulario::de),
            Msg::Duplicar(id) => {
                self.form = self.lista.iter().find(|c| c.id == id).map(|c| {
                    let mut f = Formulario::de(c);
                    f.id = None;
                    f.versao = 1;
                    f.nome = format!("{} (cópia)", c.nome);
                    f
                });
            }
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
                return carregar();
            }
            msg => {
                let Some(f) = &mut self.form else { return Task::none() };
                match msg {
                    Msg::Nome(s) => f.nome = s,
                    Msg::Descricao(a) => f.descricao.perform(a),
                    Msg::Criticidade(n) => {
                        if f.criticidades.contains(&n) {
                            f.criticidades.retain(|&x| x != n);
                        } else {
                            f.criticidades.push(n);
                        }
                    }
                    Msg::AdicionarItem => {
                        let id = f.proximo_id();
                        f.itens.push(ItemForm::novo(id));
                        return operation::focus(id_descricao(id));
                    }
                    Msg::ItemDescricao(id, s) => {
                        if let Some(i) = f.item(id) {
                            i.descricao = s;
                        }
                    }
                    Msg::ItemNovaOpcao(id, s) => {
                        if let Some(i) = f.item(id) {
                            i.nova = s;
                        }
                    }
                    Msg::ItemAdicionarOpcao(id) => {
                        if let Some(i) = f.item(id) {
                            let o = i.nova.trim().to_string();
                            if !o.is_empty() && !i.opcoes.iter().any(|x| x.to_lowercase() == o.to_lowercase()) {
                                i.opcoes.push(o);
                            }
                            i.nova.clear();
                        }
                    }
                    Msg::ItemRemoverOpcao(id, n) => {
                        if let Some(i) = f.item(id)
                            && n < i.opcoes.len()
                        {
                            i.opcoes.remove(n);
                        }
                    }
                    Msg::ItemModelo(id, m) => {
                        if let (Some(i), Some(modelo)) = (f.item(id), MODELOS_OPCOES.get(m)) {
                            i.opcoes = modelo.iter().map(|o| o.to_string()).collect();
                        }
                    }
                    Msg::ItemMover(id, subir) => {
                        if let Some(p) = f.itens.iter().position(|i| i.id == id) {
                            let destino = if subir { p.checked_sub(1) } else { Some(p + 1).filter(|&d| d < f.itens.len()) };
                            if let Some(d) = destino {
                                f.itens.swap(p, d);
                            }
                        }
                    }
                    Msg::ItemRemover(id) => f.itens.retain(|i| i.id != id),
                    Msg::Salvar => match f.campos() {
                        Ok(c) => {
                            f.erro = None;
                            self.gravando = true;
                            let id = f.id;
                            return em_segundo_plano(move || gravar(id, &c), Msg::Gravado);
                        }
                        Err(e) => f.erro = Some(e),
                    },
                    _ => {}
                }
            }
        }
        Task::none()
    }

    // ============================================================= view ===

    pub fn view(&self) -> Element<'_, Msg> {
        if let Some(v) = &self.versoes {
            let nome = v.versoes.as_ref().and_then(|r| r.as_ref().ok()).and_then(|l| l.first()).map_or("", |x| x.dados.nome.as_str());
            return v.view(format!("Versões da CheckList \"{nome}\""), Msg::FecharVersoes, Msg::VersaoEscolhida, |c| {
                view_detalhes(c, usize::MAX)
            });
        }
        match &self.form {
            Some(f) => self.view_form(f),
            None => self.view_lista(),
        }
    }

    fn view_lista(&self) -> Element<'_, Msg> {
        let mut col = column![
            row![
                text("CheckLists Inspeção Qualidade").fonte_negrito(Tipo::Titulos, 15),
                text_input("Buscar checklist ou item...", &self.busca).on_input(Msg::Busca).fonte(Tipo::Campos, 13).width(320),
                space::horizontal(),
                button(text("Atualizar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::secondary).on_press(Msg::Atualizar),
                button(text("Criar CheckList").fonte(Tipo::Botoes, 13)).padding([4, 12]).style(button::primary).on_press(Msg::Novo),
            ]
            .spacing(10)
            .align_y(Center),
            text(
                "Modelos de checklist para cada atividade (setup de máquina, qualidade da peça...). \
                 Cada item tem uma descrição e as opções de resposta. Marque os níveis de criticidade \
                 em que a checklist deve ser chamada."
            )
            .fonte(Tipo::Pequeno, 12)
            .style(text::secondary),
        ]
        .spacing(8);
        if let Some(e) = &self.erro {
            col = col.push(text(e.as_str()).fonte(Tipo::Comum, 13).style(text::danger));
        }
        if !self.carregado {
            return col.push(text("Carregando...").fonte(Tipo::Comum, 13).style(text::secondary)).into();
        }
        if self.lista.is_empty() {
            return col
                .push(
                    container(
                        column![
                            text("Nenhuma checklist criada ainda.").fonte(Tipo::Subtitulos, 14),
                            button(text("Criar CheckList").fonte(Tipo::Botoes, 13)).style(button::primary).on_press(Msg::Novo),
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
        for c in &self.lista {
            let campos = [c.nome.as_str(), c.descricao.as_str()].into_iter().chain(c.itens.iter().map(|i| i.descricao.as_str()));
            if busca.nota(campos).is_none() {
                continue;
            }
            algum = true;
            cartoes = cartoes.push(self.view_cartao(c));
        }
        if !algum {
            cartoes = cartoes.push(text("Nenhuma checklist encontrada.").fonte(Tipo::Comum, 13).style(text::secondary));
        }
        col.push(scrollable(cartoes.padding(iced::Padding::ZERO.right(16))).height(Fill)).into()
    }

    fn view_cartao<'a>(&'a self, c: &'a Checklist) -> Element<'a, Msg> {
        let id = c.id;
        let livre = !self.gravando;
        let acoes = if self.excluir == Some(id) {
            row![
                text("Excluir esta checklist?").fonte(Tipo::Pequeno, 12),
                button(text("Confirmar exclusão").fonte(Tipo::Botoes, 12))
                    .padding([4, 10])
                    .style(button::danger)
                    .on_press_maybe(livre.then_some(Msg::ConfirmarExcluir(id))),
                button(text("Cancelar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Excluir(None)),
            ]
        } else {
            row![
                button(text("Editar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::secondary).on_press(Msg::Editar(id)),
                button(text("Duplicar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Duplicar(id)),
                button(text("Versões").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Versoes(id)),
                button(text("Excluir").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Excluir(Some(id))),
            ]
        }
        .spacing(6)
        .align_y(Center);

        let topo = row![
            container(text(format!("Versão {}", versoes::rotulo(c.versao))).fonte(Tipo::Pequeno, 12)).padding([2, 8]).style(container::bordered_box),
            space::horizontal(),
            acoes,
        ]
        .spacing(10)
        .align_y(Center);
        let quem = c.atualizado_por.as_deref().map_or_else(String::new, |u| format!(" por {u}"));
        let col = column![
            topo,
            view_detalhes(c, MAX_ITENS_CARTAO),
            text(format!("Atualizada em {}{quem}", historico::hora_local(&c.atualizado_em))).fonte(Tipo::Notas, 11).style(text::secondary),
        ]
        .spacing(6);
        container(col).padding([10, 12]).width(Fill).style(container::rounded_box).into()
    }

    fn view_form<'a>(&'a self, f: &'a Formulario) -> Element<'a, Msg> {
        let titulo = row![
            button(text("← Voltar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Voltar),
            text(if f.id.is_some() { "Editar CheckList" } else { "Criar CheckList" }).fonte_negrito(Tipo::Titulos, 16),
            text(match f.id {
                Some(_) => format!("versão {} · salvar com alterações cria a {}", versoes::rotulo(f.versao), versoes::rotulo(f.versao + 1)),
                None => "será a versão 1.0".to_string(),
            })
            .fonte(Tipo::Pequeno, 12)
            .style(text::secondary),
        ]
        .spacing(10)
        .align_y(Center);

        // ---- Cabeçalho da checklist
        let mut niveis = row![].spacing(6);
        for n in NIVEIS {
            let estilo = if f.criticidades.contains(&n) { button::primary } else { button::secondary };
            niveis = niveis.push(button(text(n.to_string()).fonte_negrito(Tipo::Botoes, 14)).padding([5, 14]).style(estilo).on_press(Msg::Criticidade(n)));
        }
        let campo = |rotulo: &'a str, conteudo: Element<'a, Msg>| column![text(rotulo).fonte_negrito(Tipo::Comum, 13), conteudo].spacing(4);
        let cabecalho = column![
            campo("Nome", text_input("Ex.: Setup de máquina", &f.nome).on_input(Msg::Nome).fonte(Tipo::Campos, 13).into()),
            campo(
                "Descrição (para que serve, quando usar)",
                text_editor(&f.descricao).placeholder("Opcional").on_action(Msg::Descricao).fonte(Tipo::Campos, 13).height(90).into(),
            ),
            campo(
                "Chamada nas criticidades",
                column![
                    niveis,
                    text("Clique para marcar ou desmarcar. Nenhum marcado = a checklist não é chamada pela criticidade.")
                        .fonte(Tipo::Notas, 11)
                        .style(text::secondary),
                ]
                .spacing(4)
                .into(),
            ),
        ]
        .spacing(14)
        .width(FillPortion(2));

        // ---- Itens
        let total = f.itens.len();
        let mut itens = Column::new().spacing(8);
        for (p, item) in f.itens.iter().enumerate() {
            itens = itens.push(view_item(p, total, item));
        }
        if f.itens.is_empty() {
            itens = itens.push(text("Nenhum item ainda.").fonte(Tipo::Pequeno, 12).style(text::secondary));
        }
        itens = itens.push(
            button(text("+ Adicionar Item").fonte(Tipo::Botoes, 13)).padding([6, 14]).style(button::secondary).on_press(Msg::AdicionarItem),
        );
        let col_itens = column![
            text(format!("Itens ({total})")).fonte_negrito(Tipo::Subtitulos, 14),
            scrollable(itens.padding(iced::Padding::ZERO.right(16))).height(Fill),
        ]
        .spacing(8)
        .width(FillPortion(3));

        // ---- Rodapé
        let mut rodape = row![
            button(text(if self.gravando { "Salvando..." } else { "Salvar" }).fonte(Tipo::Botoes, 13))
                .padding([6, 16])
                .style(button::primary)
                .on_press_maybe((!self.gravando).then_some(Msg::Salvar)),
            button(text("Cancelar").fonte(Tipo::Botoes, 13)).padding([6, 16]).style(button::text).on_press(Msg::Voltar),
        ]
        .spacing(8)
        .align_y(Center);
        if let Some(e) = &f.erro {
            rodape = rodape.push(text(e.as_str()).fonte(Tipo::Comum, 13).style(text::danger));
        }

        column![titulo, row![cabecalho, col_itens].spacing(24).height(Fill), rodape].spacing(12).into()
    }
}

/// O conteúdo da checklist, só para ler (no cartão e nas versões). Mostra até `max_itens` itens.
fn view_detalhes(c: &Checklist, max_itens: usize) -> Element<'_, Msg> {
    let n = c.itens.len();
    let chamada = if c.criticidades.is_empty() {
        "Não chamada por criticidade".to_string()
    } else {
        format!("Chamada na criticidade {}", lista_niveis(&c.criticidades))
    };
    let topo = row![
        text(c.nome.as_str()).fonte_negrito(Tipo::Titulos, 15),
        text(if n == 1 { "1 item".to_string() } else { format!("{n} itens") }).fonte(Tipo::Comum, 13).style(text::secondary),
        container(text(chamada).fonte(Tipo::Pequeno, 12)).padding([2, 10]).style(container::bordered_box),
    ]
    .spacing(10)
    .align_y(Center);

    let mut col = column![topo].spacing(6);
    if !c.descricao.is_empty() {
        col = col.push(text(c.descricao.as_str()).fonte(Tipo::Comum, 13).style(text::secondary));
    }
    let mut itens = Column::new().spacing(2);
    for (i, item) in c.itens.iter().take(max_itens).enumerate() {
        itens = itens.push(
            row![
                text(format!("{}. {}", i + 1, item.descricao)).fonte(Tipo::Comum, 13).width(Fill),
                text(item.opcoes.join(" / ")).fonte(Tipo::Pequeno, 12).style(text::secondary),
            ]
            .spacing(10),
        );
    }
    if n > max_itens {
        itens = itens.push(text(format!("+ {} itens", n - max_itens)).fonte(Tipo::Pequeno, 12).style(text::secondary));
    }
    col.push(itens).into()
}

/// Um item no formulário: descrição, opções de resposta e botões de ordem.
fn view_item(p: usize, total: usize, item: &ItemForm) -> Element<'_, Msg> {
    let id = item.id;
    let topo = row![
        text(format!("Item {}", p + 1)).fonte_negrito(Tipo::Comum, 13),
        space::horizontal(),
        button(text("↑").fonte(Tipo::Botoes, 12)).padding([2, 8]).style(button::text).on_press_maybe((p > 0).then_some(Msg::ItemMover(id, true))),
        button(text("↓").fonte(Tipo::Botoes, 12)).padding([2, 8]).style(button::text).on_press_maybe((p + 1 < total).then_some(Msg::ItemMover(id, false))),
        button(text("Remover item").fonte(Tipo::Botoes, 11)).padding([2, 8]).style(button::text).on_press(Msg::ItemRemover(id)),
    ]
    .spacing(4)
    .align_y(Center);

    let descricao = text_input("Descrição do item (o que conferir)", &item.descricao)
        .id(id_descricao(id))
        .on_input(move |s| Msg::ItemDescricao(id, s))
        .fonte(Tipo::Campos, 13);

    let mut opcoes = row![text("Respostas:").fonte(Tipo::Pequeno, 12).style(text::secondary)].spacing(6).align_y(Center);
    for (n, o) in item.opcoes.iter().enumerate() {
        opcoes = opcoes.push(
            container(
                row![
                    text(o.as_str()).fonte(Tipo::Pequeno, 12),
                    button(text("×").fonte(Tipo::Botoes, 12)).padding([0, 4]).style(button::text).on_press(Msg::ItemRemoverOpcao(id, n)),
                ]
                .spacing(2)
                .align_y(Center),
            )
            .padding([1, 6])
            .style(container::bordered_box),
        );
    }
    if item.opcoes.is_empty() {
        opcoes = opcoes.push(text("nenhuma").fonte(Tipo::Pequeno, 12).style(text::danger));
    }
    let nova = row![
        text_input("Nova opção...", &item.nova)
            .on_input(move |s| Msg::ItemNovaOpcao(id, s))
            .on_submit(Msg::ItemAdicionarOpcao(id))
            .fonte(Tipo::Campos, 12)
            .width(150),
        button(text("Adicionar").fonte(Tipo::Botoes, 11)).padding([3, 8]).style(button::secondary).on_press(Msg::ItemAdicionarOpcao(id)),
    ]
    .spacing(4)
    .align_y(Center);

    let mut modelos = row![text("Modelos:").fonte(Tipo::Notas, 11).style(text::secondary)].spacing(4).align_y(Center);
    for (m, modelo) in MODELOS_OPCOES.iter().enumerate() {
        modelos = modelos.push(button(text(modelo.join(" / ")).fonte(Tipo::Botoes, 11)).padding([2, 6]).style(button::text).on_press(Msg::ItemModelo(id, m)));
    }

    container(column![topo, descricao, opcoes.wrap(), nova, modelos.wrap()].spacing(6))
        .padding([8, 10])
        .width(Fill)
        .style(container::rounded_box)
        .into()
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_a_checklist_do_servidor() {
        let c: Checklist = serde_json::from_value(json!({
            "id": 2, "nome": "Setup", "descricao": "", "criticidades": [3, 4],
            "itens": [{"id": 1, "descricao": "Molde limpo?", "opcoes": ["Sim", "Não"]}],
            "criado_em": "2026-12-04T12:00:00Z", "atualizado_em": "2026-12-04T12:00:00Z", "atualizado_por": "Ana"
        }))
        .unwrap();
        assert_eq!((c.id, c.criticidades.as_slice(), c.itens[0].opcoes.len()), (2, &[3u8, 4][..], 2));
    }

    #[test]
    fn formulario_confere_e_mantem_os_ids() {
        let mut f = Formulario { nome: " Setup ".into(), ..Formulario::default() };
        assert!(f.campos().is_err(), "sem itens");
        f.itens.push(ItemForm::novo(5));
        assert!(f.campos().is_err(), "item sem descrição");
        f.itens[0].descricao = "Molde limpo?".into();
        f.itens.push(ItemForm { descricao: "Água ligada?".into(), ..ItemForm::novo(f.proximo_id()) });
        f.criticidades = vec![4, 2];
        let c = f.campos().unwrap();
        assert_eq!(c.nome, "Setup");
        assert_eq!(c.itens.iter().map(|i| i.id).collect::<Vec<_>>(), [5, 6]);
        assert_eq!(c.itens[0].opcoes, ["Sim", "Não", "Não aplica"]);
        assert_eq!(c.criticidades, [2, 4]);
    }

    #[test]
    fn mover_e_opcoes() {
        let mut ck = Checklists::default();
        let _ = ck.update(Msg::Novo);
        let _ = ck.update(Msg::AdicionarItem);
        let _ = ck.update(Msg::ItemMover(2, true));
        let f = ck.form.as_ref().unwrap();
        assert_eq!(f.itens.iter().map(|i| i.id).collect::<Vec<_>>(), [2, 1]);
        let _ = ck.update(Msg::ItemNovaOpcao(1, " sim ".into()));
        let _ = ck.update(Msg::ItemAdicionarOpcao(1));
        let _ = ck.update(Msg::ItemModelo(2, 1));
        let f = ck.form.as_ref().unwrap();
        assert_eq!(f.itens[1].opcoes.len(), 3, "\"sim\" já existe");
        assert_eq!(f.itens[0].opcoes, ["OK", "NOK", "Não aplica"]);
    }

    #[test]
    fn niveis_e_historico() {
        assert_eq!(lista_niveis(&[3]), "3");
        assert_eq!(lista_niveis(&[3, 4, 5]), "3, 4 e 5");
        assert_eq!(descrever_mudanca("checklist_criada", &json!({"nome": "Setup", "itens": 4})), "Criou a checklist \"Setup\" (4 itens)");
    }
}
