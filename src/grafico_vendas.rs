//! Subtela "Gráfico de vendas" da aba Produtos: a venda de um ou mais itens ao longo
//! do tempo, somada por dia, mês ou ano, em colunas ou linhas.
//!
//! A quantidade é a mesma da coluna "Venda por Período" (ver `consumo.rs`): venda direta
//! mais o que saiu do item dentro de outros. Com "Juntar locais" ligado, cada item vale
//! pelo total do item de produção com as cópias.
//!
//! Aqui ficam o estado, os controles e a lista de itens; o desenho fica em `grafico.rs`.

use std::collections::BTreeMap;

use chrono::{Datelike, Months, NaiveDate};
use iced::{
    Alignment::Center,
    Element,
    Length::Fill,
    Theme,
    widget::{button, canvas, center, column, container, row, rule, scrollable, space, text, text_input, toggler},
};
use serde::{Deserialize, Serialize};

use crate::{
    calendario,
    coleta::Analise,
    consumo::{self, Atalho, BaseData, ConsumoPeriodo, Periodo, data_br},
    filtro::Busca,
    fmt,
    fontes::{ComFonte, Tipo},
    grafico::{self, Forma, Grafico, Serie},
    gui::Ponta,
    locais::Locais,
    modelo::{Produto, VendaConcluida},
    sessao::PeriodoSalvo,
};

const MAX_RESULTADOS: usize = 8;
const MESES: [&str; 12] = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];

/// Tamanho de cada fatia do tempo no gráfico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Escala {
    Dia,
    #[default]
    Mes,
    Ano,
}

impl Escala {
    const TODAS: [Escala; 3] = [Self::Dia, Self::Mes, Self::Ano];

    fn rotulo(self) -> &'static str {
        match self {
            Self::Dia => "Dia",
            Self::Mes => "Mês",
            Self::Ano => "Ano",
        }
    }

    /// Primeiro dia da fatia em que a data cai.
    fn inicio(self, d: NaiveDate) -> NaiveDate {
        match self {
            Self::Dia => d,
            Self::Mes => d.with_day(1).unwrap_or(d),
            Self::Ano => NaiveDate::from_ymd_opt(d.year(), 1, 1).unwrap_or(d),
        }
    }

    /// Começo da fatia seguinte à que começa em `inicio`.
    fn seguinte(self, inicio: NaiveDate) -> Option<NaiveDate> {
        match self {
            Self::Dia => inicio.succ_opt(),
            Self::Mes => inicio.checked_add_months(Months::new(1)),
            Self::Ano => inicio.checked_add_months(Months::new(12)),
        }
    }

    /// Todas as fatias do período, inclusive as sem venda.
    fn fatias(self, p: Periodo) -> Vec<NaiveDate> {
        std::iter::successors(Some(self.inicio(p.de)), |d| self.seguinte(*d)).take_while(|d| *d <= p.ate).collect()
    }

    /// A fatia inteira, do primeiro ao último dia.
    fn inteira(self, inicio: NaiveDate) -> Periodo {
        Periodo { de: inicio, ate: self.seguinte(inicio).and_then(|d| d.pred_opt()).unwrap_or(inicio) }
    }

    /// Os dias da fatia que o período pega (menos que ela toda, nas pontas).
    fn recorte(self, inicio: NaiveDate, p: Periodo) -> Periodo {
        let toda = self.inteira(inicio);
        Periodo { de: toda.de.max(p.de), ate: toda.ate.min(p.ate) }
    }

    fn incompleta(self, inicio: NaiveDate, p: Periodo) -> bool {
        self.recorte(inicio, p) != self.inteira(inicio)
    }

    /// Nome da fatia embaixo do gráfico: "05/11", "nov/26", "2026".
    fn curto(self, d: NaiveDate) -> String {
        match self {
            Self::Dia => d.format("%d/%m").to_string(),
            Self::Mes => format!("{}/{:02}", MESES[d.month0() as usize], d.year().rem_euclid(100)),
            Self::Ano => d.year().to_string(),
        }
    }

    /// Nome da fatia no quadro que segue o mouse.
    fn longo(self, inicio: NaiveDate, p: Periodo) -> String {
        let nome = match self {
            Self::Dia => return data_br(inicio),
            Self::Mes => format!("{}/{}", MESES[inicio.month0() as usize], inicio.year()),
            Self::Ano => inicio.year().to_string(),
        };
        if self.incompleta(inicio, p) { format!("{nome} ({})", self.recorte(inicio, p).texto()) } else { nome }
    }
}

/// Os últimos 12 meses, começando no dia 1º (para o primeiro mês sair inteiro).
fn ultimos_12_meses(hoje: NaiveDate) -> Periodo {
    let mes = Escala::Mes.inicio(hoje);
    Periodo { de: mes.checked_sub_months(Months::new(11)).unwrap_or(mes), ate: hoje }
}

/// Da primeira venda concluída até hoje. Datas absurdas (ano digitado errado) não contam.
fn desde_o_inicio(vendas: &[VendaConcluida], base: BaseData, hoje: NaiveDate) -> Option<Periodo> {
    let de = vendas.iter().filter_map(|v| base.data(v)).filter(|d| d.year() >= 2000).min()?;
    Some(Periodo { de, ate: hoje.max(de) })
}

/// Item escolhido. A cor é dele: não muda quando outro sai da lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub codigo: i64,
    pub cor: usize,
}

/// Como a subtela fica guardada na sessão deste computador.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Salvo {
    pub aberto: bool,
    pub itens: Vec<Item>,
    pub escala: Escala,
    pub forma: Forma,
    /// `None` = os últimos 12 meses, que acompanham a data.
    pub periodo: Option<PeriodoSalvo>,
    pub base: BaseData,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Abrir,
    Fechar,
    /// Liga ou desliga o "Juntar locais" da aba Produtos (tratada em `gui.rs`).
    Juntar(bool),
    Busca(String),
    /// Enter na busca: adiciona o primeiro resultado.
    Enter,
    Adicionar(i64),
    /// Tira o item (com os locais juntados, ele e as cópias dele).
    Remover(i64),
    Limpar,
    Escala(Escala),
    Forma(Forma),
    Base(BaseData),
    Periodo(Periodo),
    /// Abre (ou fecha) o calendário de uma das datas.
    Calendario(Ponta),
    MesDoCalendario(NaiveDate),
    Dia(NaiveDate),
}

pub struct GraficoVendas {
    pub aberto: bool,
    itens: Vec<Item>,
    escala: Escala,
    forma: Forma,
    periodo: Periodo,
    base: BaseData,
    busca: String,
    /// Data sendo escolhida e o mês à mostra.
    calendario: Option<(Ponta, NaiveDate)>,
    /// Consumo de todos os itens em cada fatia que teve venda.
    fatias: BTreeMap<NaiveDate, ConsumoPeriodo>,
}

impl Default for GraficoVendas {
    fn default() -> Self {
        Self::da_sessao(Salvo::default())
    }
}

impl GraficoVendas {
    pub fn da_sessao(s: Salvo) -> Self {
        let mut itens: Vec<Item> = Vec::new();
        for i in s.itens {
            if i.cor < grafico::MAX_SERIES && !itens.iter().any(|x| x.codigo == i.codigo || x.cor == i.cor) {
                itens.push(i);
            }
        }
        Self {
            aberto: s.aberto,
            itens,
            escala: s.escala,
            forma: s.forma,
            periodo: s.periodo.and_then(|p| p.periodo()).unwrap_or_else(|| ultimos_12_meses(consumo::hoje())),
            base: s.base,
            busca: String::new(),
            calendario: None,
            fatias: BTreeMap::new(),
        }
    }

    pub fn sessao(&self) -> Salvo {
        Salvo {
            aberto: self.aberto,
            itens: self.itens.clone(),
            escala: self.escala,
            forma: self.forma,
            periodo: (self.periodo != ultimos_12_meses(consumo::hoje())).then(|| PeriodoSalvo::de(self.periodo)),
            base: self.base,
        }
    }

    pub fn vazio(&self) -> bool {
        self.itens.is_empty()
    }

    /// Refaz as fatias: mudaram os dados, o período ou a escala. Fechada, não calcula nada.
    pub fn recalcular(&mut self, a: Option<&Analise>, locais: &Locais) {
        self.fatias = match a.and_then(|a| Some((a, a.vendas_concluidas.as_deref()?))) {
            Some((a, vendas)) if self.aberto => {
                let escala = self.escala;
                consumo::consumo_por_fatia(vendas, a.composicoes.as_ref(), locais, self.periodo, self.base, |d| escala.inicio(d))
            }
            _ => BTreeMap::new(),
        };
    }

    pub fn update(&mut self, msg: Msg, a: Option<&Analise>, locais: &Locais, juntar: bool) {
        let antes = (self.aberto, self.escala, self.periodo, self.base);
        match msg {
            Msg::Abrir => self.aberto = true,
            Msg::Fechar => {
                self.aberto = false;
                self.calendario = None;
            }
            Msg::Juntar(_) => {}
            Msg::Busca(s) => self.busca = s,
            Msg::Enter => {
                if let Some(c) = a.and_then(|a| self.resultados(a, juntar.then_some(locais)).first().map(|p| p.codigo)) {
                    self.adicionar(c);
                }
            }
            Msg::Adicionar(c) => self.adicionar(c),
            Msg::Remover(c) => {
                let locais = juntar.then_some(locais);
                self.itens.retain(|i| dono(i.codigo, locais) != c);
            }
            Msg::Limpar => self.itens.clear(),
            Msg::Escala(e) => self.escala = e,
            Msg::Forma(f) => self.forma = f,
            Msg::Base(b) => self.base = b,
            Msg::Periodo(p) => {
                self.periodo = p;
                self.calendario = None;
            }
            Msg::Calendario(ponta) => {
                self.calendario = match self.calendario {
                    Some((p, _)) if p == ponta => None,
                    _ => Some((ponta, calendario::inicio_do_mes(self.data_da(ponta)))),
                };
            }
            Msg::MesDoCalendario(mes) => {
                if let Some((_, m)) = &mut self.calendario {
                    *m = mes;
                }
            }
            Msg::Dia(d) => {
                self.periodo = match self.calendario.take() {
                    Some((Ponta::Inicio, _)) => self.periodo.com_inicio(d),
                    Some((Ponta::Fim, _)) => self.periodo.com_fim(d),
                    None => self.periodo,
                };
            }
        }
        if antes != (self.aberto, self.escala, self.periodo, self.base) {
            self.recalcular(a, locais);
        }
    }

    fn data_da(&self, ponta: Ponta) -> NaiveDate {
        match ponta {
            Ponta::Inicio => self.periodo.de,
            Ponta::Fim => self.periodo.ate,
        }
    }

    /// Adiciona com a primeira cor livre; cheia, não faz nada.
    fn adicionar(&mut self, codigo: i64) {
        if self.itens.iter().any(|i| i.codigo == codigo) {
            return;
        }
        if let Some(cor) = (0..grafico::MAX_SERIES).find(|c| !self.itens.iter().any(|i| i.cor == *c)) {
            self.itens.push(Item { codigo, cor });
        }
    }

    /// Itens à mostra. Com os locais juntados, a cópia vira o item de produção dela, e quem
    /// foi escolhido mais de uma vez assim aparece uma vez só.
    fn visiveis(&self, locais: Option<&Locais>) -> Vec<Item> {
        let mut v: Vec<Item> = Vec::new();
        for i in &self.itens {
            let codigo = dono(i.codigo, locais);
            if !v.iter().any(|x| x.codigo == codigo) {
                v.push(Item { codigo, cor: i.cor });
            }
        }
        v
    }

    /// Produtos que a busca acha e ainda não estão no gráfico, os mais parecidos primeiro.
    fn resultados<'a>(&self, a: &'a Analise, locais: Option<&Locais>) -> Vec<&'a Produto> {
        let busca = Busca::nova(&self.busca);
        if busca.vazia() {
            return Vec::new();
        }
        let ja = self.visiveis(locais);
        let nota = |p: &Produto| busca.nota([p.descricao.as_str(), &p.codigo_proprio, &p.codigo.to_string()]);
        let mut achados: Vec<(i64, &Produto)> = a
            .produtos
            .values()
            .filter(|p| locais.is_none_or(|l| !l.copias.contains(&p.codigo)) && !ja.iter().any(|i| i.codigo == p.codigo))
            .filter_map(|p| {
                // Juntado, acha o item de produção pelo código ou descrição de qualquer cópia.
                let n = match locais {
                    Some(l) => l.codigos(p).filter_map(|c| a.produtos.get(&c)).filter_map(nota).max(),
                    None => nota(p),
                };
                Some((n?, p))
            })
            .collect();
        achados.sort_by(|(nx, x), (ny, y)| ny.cmp(nx).then(x.descricao.cmp(&y.descricao)).then(x.codigo.cmp(&y.codigo)));
        achados.into_iter().take(MAX_RESULTADOS).map(|(_, p)| p).collect()
    }

    /// Quantidade do item em cada fatia.
    fn valores(&self, codigo: i64, fatias: &[NaiveDate], juntar: bool) -> Vec<f64> {
        fatias.iter().map(|d| self.fatias.get(d).map_or(0.0, |c| c.de(codigo, juntar))).collect()
    }

    // ============================================================ view ===

    pub fn view<'a>(&'a self, a: &'a Analise, locais: &'a Locais, juntar: bool) -> Element<'a, Msg> {
        let locais = juntar.then_some(locais);
        let fatias = self.escala.fatias(self.periodo);
        let series: Vec<(Item, Vec<f64>)> =
            self.visiveis(locais).into_iter().map(|i| (i, self.valores(i.codigo, &fatias, juntar))).collect();

        let topo = row![
            button(text("‹ Voltar aos produtos").fonte(Tipo::Botoes, 13)).style(button::secondary).on_press(Msg::Fechar),
            text("Gráfico de vendas").fonte_negrito(Tipo::Titulos, 16),
            space::horizontal(),
            toggler(juntar).label("Juntar locais (almoxarifado, transformação...)").on_toggle(Msg::Juntar),
        ]
        .spacing(14)
        .align_y(Center);

        let corpo = row![
            container(self.view_grafico(a, &fatias, &series)).width(Fill).height(Fill).padding(12).style(cartao),
            self.view_itens(a, locais, &series),
        ]
        .spacing(12)
        .height(Fill);

        let mut tela = column![topo, self.view_controles(a)].spacing(10);
        if let Some((ponta, mes)) = self.calendario {
            tela = tela.push(calendario::view(
                mes,
                self.data_da(ponta),
                self.periodo,
                consumo::hoje(),
                Msg::Dia,
                Msg::MesDoCalendario,
            ));
        }
        tela.push(corpo).into()
    }

    fn view_controles<'a>(&'a self, a: &'a Analise) -> Element<'a, Msg> {
        let data = |ponta: Ponta| {
            let ativo = self.calendario.is_some_and(|(p, _)| p == ponta);
            opcao(format!("{}  ▾", data_br(self.data_da(ponta))), ativo, Msg::Calendario(ponta))
        };
        let hoje = consumo::hoje();
        let mut atalhos: Vec<(&str, Periodo)> = Atalho::TODOS.iter().map(|at| (at.rotulo(), at.periodo(hoje))).collect();
        atalhos.push(("Últimos 12 meses", ultimos_12_meses(hoje)));
        if let Some(p) = a.vendas_concluidas.as_deref().and_then(|v| desde_o_inicio(v, self.base, hoje)) {
            atalhos.push(("Tudo", p));
        }
        let mut periodo = row![data(Ponta::Inicio), text("a").fonte(Tipo::Pequeno, 12), data(Ponta::Fim)].spacing(6).align_y(Center);
        for (nome, p) in atalhos {
            periodo = periodo.push(opcao(nome, p == self.periodo, Msg::Periodo(p)));
        }
        row![
            grupo("Período", periodo),
            grupo("Somar por", row(Escala::TODAS.map(|e| opcao(e.rotulo(), e == self.escala, Msg::Escala(e)))).spacing(6)),
            grupo("Gráfico de", row(Forma::TODAS.map(|f| opcao(f.rotulo(), f == self.forma, Msg::Forma(f)))).spacing(6)),
            grupo("Período pela", row(BaseData::TODAS.map(|b| opcao(b.rotulo(), b == self.base, Msg::Base(b)))).spacing(6)),
        ]
        .spacing(20)
        .wrap()
        .vertical_spacing(8)
        .into()
    }

    fn view_grafico<'a>(&'a self, a: &'a Analise, fatias: &[NaiveDate], series: &[(Item, Vec<f64>)]) -> Element<'a, Msg> {
        let aviso = |s: &'a str| center(text(s).fonte(Tipo::Comum, 14).style(text::secondary)).into();
        if a.vendas_concluidas.is_none() {
            return aviso("O servidor ainda não guarda os pedidos concluídos: atualize o servidor.");
        }
        if series.is_empty() {
            return aviso("Busque um item ao lado e adicione para ver as vendas dele. Dá para comparar até 8 itens.");
        }
        let unidade = |c: i64| a.produtos.get(&c).map_or("", |p| p.unidade.trim());
        let desenho = Grafico {
            forma: self.forma,
            rotulos: fatias.iter().map(|d| self.escala.curto(*d)).collect(),
            titulos: fatias.iter().map(|d| self.escala.longo(*d, self.periodo)).collect(),
            series: series
                .iter()
                .map(|(i, valores)| Serie {
                    nome: nome_do(a, i.codigo),
                    unidade: unidade(i.codigo).to_string(),
                    cor: i.cor,
                    valores: valores.clone(),
                })
                .collect(),
        };

        let primeira = unidade(series[0].0.codigo);
        let mesma = series.iter().all(|(i, _)| unidade(i.codigo).eq_ignore_ascii_case(primeira));
        let titulo = format!(
            "Quantidade vendida por {}{}",
            self.escala.rotulo().to_lowercase(),
            if mesma && !primeira.is_empty() { format!(" ({primeira})") } else { String::new() }
        );
        let mut col = column![
            text(titulo).fonte_negrito(Tipo::Subtitulos, 14),
            text(format!("Pedidos concluídos de {}, contando o que saiu dentro de outros itens.", self.periodo.texto()))
                .fonte(Tipo::Pequeno, 12)
                .style(text::secondary),
            canvas(desenho).width(Fill).height(Fill),
        ]
        .spacing(6);
        if !mesma {
            col = col.push(
                text("Atenção: os itens têm unidades diferentes e estão na mesma escala.").fonte(Tipo::Pequeno, 12).style(text::warning),
            );
        }
        if series.iter().all(|(_, v)| v.iter().all(|q| *q == 0.0)) {
            col = col.push(text("Nenhuma venda destes itens no período.").fonte(Tipo::Pequeno, 12).style(text::secondary));
        }
        // As pontas cortadas pelo período parecem queda nas vendas: avisa.
        let mut cortadas: Vec<NaiveDate> = fatias.first().into_iter().chain(fatias.last()).copied().collect();
        cortadas.dedup();
        cortadas.retain(|d| self.escala.incompleta(*d, self.periodo));
        if !cortadas.is_empty() {
            let quais: Vec<String> = cortadas
                .iter()
                .map(|d| format!("{} conta só de {}", self.escala.curto(*d), self.escala.recorte(*d, self.periodo).texto()))
                .collect();
            col = col.push(text(format!("{}.", quais.join("; "))).fonte(Tipo::Pequeno, 12).style(text::secondary));
        }
        col.into()
    }

    /// Painel da direita: busca e itens do gráfico, que também serve de legenda.
    fn view_itens<'a>(&'a self, a: &'a Analise, locais: Option<&'a Locais>, series: &[(Item, Vec<f64>)]) -> Element<'a, Msg> {
        let cheio = self.itens.len() >= grafico::MAX_SERIES;
        let mut col = column![
            text(format!("Itens no gráfico ({})", series.len())).fonte_negrito(Tipo::Subtitulos, 14),
            text_input("Buscar item por código ou nome...", &self.busca)
                .on_input(Msg::Busca)
                .on_submit(Msg::Enter)
                .fonte(Tipo::Campos, 13)
                .width(Fill),
        ]
        .spacing(8);

        let mut lista = column![].spacing(6);
        if cheio {
            col = col.push(
                text(format!("Limite de {} itens: tire um para adicionar outro.", grafico::MAX_SERIES))
                    .fonte(Tipo::Pequeno, 12)
                    .style(text::warning),
            );
        } else if !self.busca.trim().is_empty() {
            let achados = self.resultados(a, locais);
            if achados.is_empty() {
                lista = lista.push(text("Nenhum outro item encontrado.").fonte(Tipo::Pequeno, 12).style(text::secondary));
            }
            for p in achados {
                lista = lista.push(
                    button(
                        column![
                            text(format!("+ {}", p.descricao)).fonte(Tipo::Pequeno, 12),
                            text(format!("Cód. {}  ·  {}", p.codigo, p.codigo_proprio)).fonte(Tipo::Notas, 11).style(text::secondary),
                        ]
                        .spacing(1),
                    )
                    .width(Fill)
                    .padding([4, 8])
                    .style(button::text)
                    .on_press(Msg::Adicionar(p.codigo)),
                );
            }
            lista = lista.push(rule::horizontal(1));
        }

        for (i, valores) in series {
            let p = a.produtos.get(&i.codigo);
            let cor = i.cor;
            let marca = container(space().width(12).height(12)).style(move |t: &Theme| container::Style {
                background: Some(grafico::cor_da_serie(cor, t).into()),
                border: iced::border::rounded(3),
                ..container::Style::default()
            });
            let total: f64 = valores.iter().sum();
            let codigos = p.map_or_else(|| format!("Cód. {}", i.codigo), |p| format!("Cód. {}  ·  {}", p.codigo, p.codigo_proprio));
            lista = lista.push(
                row![
                    container(marca).padding(iced::Padding { top: 3.0, ..iced::Padding::ZERO }),
                    column![
                        text(nome_do(a, i.codigo)).fonte(Tipo::Comum, 13),
                        text(codigos).fonte(Tipo::Notas, 11).style(text::secondary),
                        text(format!("Total no período: {} {}", fmt::qtd(total), p.map_or("", |p| p.unidade.as_str())))
                            .fonte_negrito(Tipo::Pequeno, 12),
                    ]
                    .spacing(1)
                    .width(Fill),
                    button(text("×").fonte(Tipo::Botoes, 13)).padding([0, 8]).style(button::text).on_press(Msg::Remover(i.codigo)),
                ]
                .spacing(8),
            );
        }
        if series.len() > 1 {
            lista = lista.push(button(text("Tirar todos").fonte(Tipo::Botoes, 12)).padding([2, 8]).style(button::secondary).on_press(Msg::Limpar));
        }
        col = col.push(scrollable(lista.padding(iced::Padding { right: 14.0, ..iced::Padding::ZERO })).height(Fill));
        container(col).padding(12).width(340).height(Fill).style(container::bordered_box).into()
    }
}

/// Código que vale no gráfico: com os locais juntados, a cópia vira o item de produção.
fn dono(codigo: i64, locais: Option<&Locais>) -> i64 {
    locais
        .filter(|l| l.copias.contains(&codigo))
        .and_then(|l| l.outros.iter().find(|(_, v)| v.iter().any(|x| x.codigo == codigo)))
        .map_or(codigo, |(alvo, _)| *alvo)
}

fn nome_do(a: &Analise, codigo: i64) -> String {
    a.produtos.get(&codigo).map_or_else(|| format!("Item {codigo} (fora do cadastro)"), |p| p.descricao.clone())
}

fn grupo<'a>(rotulo: &'a str, conteudo: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    column![text(rotulo).fonte(Tipo::Pequeno, 12).style(text::secondary), conteudo.into()].spacing(4).into()
}

/// Botão de uma escolha; a ativa fica em destaque.
fn opcao<'a>(rotulo: impl text::IntoFragment<'a>, ativa: bool, msg: Msg) -> Element<'a, Msg> {
    button(text(rotulo).fonte(Tipo::Botoes, 12))
        .padding([3, 10])
        .style(if ativa { button::primary } else { button::secondary })
        .on_press(msg)
        .into()
}

/// Fundo do gráfico: o mesmo para o qual as cores das séries foram conferidas.
fn cartao(theme: &Theme) -> container::Style {
    container::Style { background: Some(grafico::Tinta::do_tema(theme).fundo.into()), ..container::bordered_box(theme) }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::locais::Local;

    fn d(a: i32, m: u32, dia: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, dia).unwrap()
    }

    #[test]
    fn fatias_cobrem_o_periodo_inteiro() {
        let p = Periodo { de: d(2025, 11, 20), ate: d(2026, 2, 10) };
        assert_eq!(Escala::Mes.fatias(p), [d(2025, 11, 1), d(2025, 12, 1), d(2026, 1, 1), d(2026, 2, 1)]);
        assert_eq!(Escala::Ano.fatias(p), [d(2025, 1, 1), d(2026, 1, 1)]);
        assert_eq!(Escala::Dia.fatias(p).len(), 83);
        assert_eq!(Escala::Mes.curto(d(2025, 11, 1)), "nov/25");
        // Só as pontas são cortadas pelo período.
        assert_eq!(Escala::Mes.longo(d(2025, 11, 1), p), "nov/2025 (20/11/2025 a 30/11/2025)");
        assert_eq!(Escala::Mes.longo(d(2025, 12, 1), p), "dez/2025");
        assert!(!Escala::Dia.incompleta(d(2025, 11, 20), p));
        assert_eq!(ultimos_12_meses(d(2026, 12, 11)), Periodo { de: d(2026, 1, 1), ate: d(2026, 12, 11) });
    }

    #[test]
    fn cor_e_do_item_e_copias_juntadas_aparecem_uma_vez() {
        let mut g = GraficoVendas::default();
        for c in [10, 11, 20] {
            g.adicionar(c);
        }
        g.adicionar(10);
        let mut locais = Locais::default();
        locais.outros.insert(10, vec![Local { nome: "Almoxarifado".into(), codigo: 11, codigo_proprio: String::new(), estoque: 0.0 }]);
        locais.copias.insert(11);
        assert_eq!(g.visiveis(None).len(), 3);
        assert_eq!(g.visiveis(Some(&locais)), [Item { codigo: 10, cor: 0 }, Item { codigo: 20, cor: 2 }]);

        // Tirar o juntado leva a cópia junto; quem fica mantém a cor e o novo pega a livre.
        g.update(Msg::Remover(10), None, &locais, true);
        g.adicionar(30);
        assert_eq!(g.itens, [Item { codigo: 20, cor: 2 }, Item { codigo: 30, cor: 0 }]);
        for c in 100..120 {
            g.adicionar(c);
        }
        assert_eq!(g.itens.len(), grafico::MAX_SERIES);
        assert_eq!(GraficoVendas::da_sessao(g.sessao()).itens, g.itens);
    }
}
