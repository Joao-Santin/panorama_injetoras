//! Versões dos documentos da Qualidade (Dados P/ OP e checklists).
//!
//! O servidor soma 1 à versão a cada gravação que muda o documento e guarda o
//! documento inteiro de cada versão (`/api/panorama/{dados-op,checklists}/{id}/versoes`).
//! Na tela a versão `n` aparece como `1.0, 1.1 ... 1.9, 2.0...` ([`rotulo`]).
//! As versões ficam mesmo depois que o documento é excluído.

use anyhow::Result;
use iced::{
    Alignment::Center,
    Element,
    Length::Fill,
    widget::{Column, button, column, container, row, scrollable, space, text},
};
use serde::{Deserialize, de::DeserializeOwned};

use crate::{
    api::Servidor,
    fontes::{ComFonte, Tipo},
    historico,
};

/// Versão `n` (1, 2, 3...) como aparece na tela: 1 → "1.0", 10 → "1.9", 11 → "2.0".
pub fn rotulo(n: u32) -> String {
    let n = n.max(1) - 1;
    format!("{}.{}", 1 + n / 10, n % 10)
}

pub fn versao_padrao() -> u32 {
    1
}

/// Uma versão guardada: o documento inteiro como era.
#[derive(Debug, Clone, Deserialize)]
pub struct Versao<T> {
    pub versao: u32,
    pub dados: T,
    pub criado_em: String,
    #[serde(default)]
    pub criado_por: Option<String>,
}

/// Todas as versões do documento em `caminho` (ex.: `/api/panorama/dados-op/4`),
/// da mais nova à mais antiga.
pub fn listar<T: DeserializeOwned>(caminho: &str) -> Result<Vec<Versao<T>>> {
    Servidor::new()?.get(&format!("{caminho}/versoes"))
}

/// Subsubtela "Versões" de um documento.
#[derive(Debug)]
pub struct Visor<T> {
    pub id: i64,
    /// `None` enquanto carrega. Da mais nova (posição 0) à mais antiga.
    pub versoes: Option<Result<Vec<Versao<T>>, String>>,
    /// Posição da versão mostrada.
    pub atual: usize,
}

impl<T> Visor<T> {
    pub fn novo(id: i64) -> Self {
        Self { id, versoes: None, atual: 0 }
    }

    pub fn carregou(&mut self, r: Result<Vec<Versao<T>>, String>) {
        self.versoes = Some(r);
        self.atual = 0;
    }

    pub fn escolher(&mut self, p: usize) {
        if let Some(Ok(v)) = &self.versoes
            && p < v.len()
        {
            self.atual = p;
        }
    }

    pub fn view<'a, M: Clone + 'a>(
        &'a self,
        titulo: String,
        voltar: M,
        escolher: fn(usize) -> M,
        corpo: impl Fn(&'a T) -> Element<'a, M>,
    ) -> Element<'a, M> {
        let topo = row![
            button(text("← Voltar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(voltar),
            text(titulo).fonte_negrito(Tipo::Titulos, 16),
        ]
        .spacing(10)
        .align_y(Center);
        let versoes = match &self.versoes {
            None => return column![topo, text("Carregando versões...").fonte(Tipo::Comum, 13).style(text::secondary)].spacing(12).into(),
            Some(Err(e)) => return column![topo, text(format!("Não consegui ler as versões: {e}")).fonte(Tipo::Comum, 13).style(text::danger)].spacing(12).into(),
            Some(Ok(v)) if v.is_empty() => return column![topo, text("Nenhuma versão guardada.").fonte(Tipo::Comum, 13).style(text::secondary)].spacing(12).into(),
            Some(Ok(v)) => v,
        };
        let p = self.atual.min(versoes.len() - 1);
        let v = &versoes[p];
        let quem = |v: &Versao<T>| v.criado_por.as_deref().map_or_else(String::new, |u| format!(" · {u}"));

        // ---- Lista de versões (a mais nova em cima)
        let mut lista = Column::new().spacing(4);
        for (i, x) in versoes.iter().enumerate() {
            let mut nome = row![text(format!("Versão {}", rotulo(x.versao))).fonte_negrito(Tipo::Comum, 13)].spacing(6).align_y(Center);
            if i == 0 {
                nome = nome.push(text("atual").fonte(Tipo::Notas, 11).style(text::success));
            }
            let linha = column![nome, text(format!("{}{}", historico::hora_local(&x.criado_em), quem(x))).fonte(Tipo::Notas, 11)].spacing(1);
            lista = lista.push(
                button(linha)
                    .width(Fill)
                    .padding([4, 8])
                    .style(if i == p { button::primary } else { button::text })
                    .on_press(escolher(i)),
            );
        }
        let lista = container(scrollable(lista.padding(iced::Padding::ZERO.right(12))).height(Fill))
            .padding(6)
            .width(250)
            .style(container::bordered_box);

        // ---- A versão escolhida
        let situacao = if p == 0 {
            text("Versão atual").fonte(Tipo::Pequeno, 12).style(text::success)
        } else {
            let seguinte = &versoes[p - 1];
            text(format!("Substituída pela {} em {}", rotulo(seguinte.versao), historico::hora_local(&seguinte.criado_em)))
                .fonte(Tipo::Pequeno, 12)
                .style(text::warning)
        };
        let navegar = row![
            button(text("◀ Anterior").fonte(Tipo::Botoes, 12))
                .padding([4, 10])
                .style(button::secondary)
                .on_press_maybe((p + 1 < versoes.len()).then(|| escolher(p + 1))),
            text(format!("Versão {}", rotulo(v.versao))).fonte_negrito(Tipo::Titulos, 18),
            button(text("Próxima ▶").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::secondary).on_press_maybe((p > 0).then(|| escolher(p - 1))),
            space::horizontal(),
            situacao,
        ]
        .spacing(10)
        .align_y(Center);
        let salva = text(format!("Salva em {}{}", historico::hora_local(&v.criado_em), quem(v))).fonte(Tipo::Pequeno, 12).style(text::secondary);
        let detalhe = column![
            navegar,
            salva,
            container(scrollable(container(corpo(&v.dados)).padding(iced::Padding::ZERO.right(16))).height(Fill))
                .padding([10, 12])
                .width(Fill)
                .style(container::rounded_box),
        ]
        .spacing(8)
        .width(Fill);

        column![topo, row![lista, detalhe].spacing(16).height(Fill)].spacing(12).into()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn rotulo_das_versoes() {
        let r: Vec<String> = [0, 1, 2, 10, 11, 12, 20, 21, 101].into_iter().map(rotulo).collect();
        assert_eq!(r, ["1.0", "1.0", "1.1", "1.9", "2.0", "2.1", "2.9", "3.0", "11.0"]);
    }

    #[test]
    fn navega_so_dentro_da_lista() {
        let mut v: Visor<u8> = Visor::novo(1);
        let x = |n| Versao { versao: n, dados: 0, criado_em: String::new(), criado_por: None };
        v.carregou(Ok(vec![x(2), x(1)]));
        v.escolher(1);
        assert_eq!(v.atual, 1);
        v.escolher(5);
        assert_eq!(v.atual, 1);
    }
}
