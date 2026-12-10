//! Calendário de um mês para escolher uma data (o iced não tem um pronto).
//! Mostra o mês com os dias em grade, as setas para o mês anterior e o seguinte,
//! a data escolhida em destaque e os dias do período em tom mais claro.

use chrono::{Datelike, Months, NaiveDate};
use iced::{
    Alignment::Center,
    Element,
    Length::Fill,
    Theme,
    widget::{Column, button, column, container, row, space, text},
};

use crate::{
    consumo::Periodo,
    fontes::{ComFonte, Tipo},
};

const MESES: [&str; 12] =
    ["Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro", "Outubro", "Novembro", "Dezembro"];
const DIAS_DA_SEMANA: [&str; 7] = ["D", "S", "T", "Q", "Q", "S", "S"];
const LADO: f32 = 36.0;

/// Primeiro dia do mês de `d`.
pub fn inicio_do_mes(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

/// "Novembro de 2026".
fn titulo(mes: NaiveDate) -> String {
    format!("{} de {}", MESES[mes.month0() as usize], mes.year())
}

/// Dias da grade, semana a semana (domingo primeiro); `None` = casa vazia fora do mês.
fn semanas(mes: NaiveDate) -> Vec<[Option<NaiveDate>; 7]> {
    let inicio = inicio_do_mes(mes);
    let fim = inicio.checked_add_months(Months::new(1)).and_then(|d| d.pred_opt()).unwrap_or(inicio);
    let mut semanas = Vec::new();
    let mut semana = [None; 7];
    let mut col = inicio.weekday().num_days_from_sunday() as usize;
    for d in inicio.iter_days().take_while(|d| *d <= fim) {
        semana[col] = Some(d);
        col += 1;
        if col == 7 {
            semanas.push(std::mem::take(&mut semana));
            col = 0;
        }
    }
    if col > 0 {
        semanas.push(semana);
    }
    semanas
}

/// O calendário de `mes`. `escolhida` fica em destaque e os dias de `periodo`, realçados.
pub fn view<'a, M: Clone + 'a>(
    mes: NaiveDate,
    escolhida: NaiveDate,
    periodo: Periodo,
    hoje: NaiveDate,
    ao_escolher: impl Fn(NaiveDate) -> M,
    ao_mudar_mes: impl Fn(NaiveDate) -> M,
) -> Element<'a, M> {
    let mes = inicio_do_mes(mes);
    let anterior = mes.checked_sub_months(Months::new(1)).unwrap_or(mes);
    let seguinte = mes.checked_add_months(Months::new(1)).unwrap_or(mes);
    let seta = |rotulo: &'a str, alvo: NaiveDate| {
        button(text(rotulo).fonte(Tipo::Botoes, 13)).padding([2, 10]).style(button::text).on_press(ao_mudar_mes(alvo))
    };
    let cabecalho = row![
        seta("‹", anterior),
        container(text(titulo(mes)).fonte(Tipo::Comum, 13)).center_x(Fill),
        seta("›", seguinte),
    ]
    .align_y(Center);

    let nomes = row(DIAS_DA_SEMANA.iter().map(|d| {
        container(text(*d).fonte(Tipo::Notas, 11).style(text::secondary)).center_x(LADO).into()
    }));

    let mut grade = Column::new().spacing(2);
    for semana in semanas(mes) {
        grade = grade.push(row(semana.iter().map(|dia| -> Element<'a, M> {
            let Some(d) = *dia else { return space().width(LADO).height(LADO).into() };
            let (no_periodo, e_escolhida, e_hoje) = (periodo.contem(d), d == escolhida, d == hoje);
            let rotulo = text(d.day().to_string()).fonte(Tipo::Pequeno, 12).width(Fill).center();
            button(rotulo)
                .width(LADO)
                .height(LADO)
                .padding(0)
                .style(move |theme: &Theme, status| estilo_dia(theme, status, e_escolhida, no_periodo, e_hoje))
                .on_press(ao_escolher(d))
                .into()
        })));
    }

    container(column![cabecalho, nomes, grade].spacing(4).width(LADO * 7.0))
        .padding(8)
        .style(container::bordered_box)
        .into()
}

fn estilo_dia(theme: &Theme, status: button::Status, escolhida: bool, no_periodo: bool, hoje: bool) -> button::Style {
    let p = theme.extended_palette();
    let mut s = if escolhida { button::primary(theme, status) } else { button::text(theme, status) };
    if !escolhida && no_periodo {
        s.background = Some(p.primary.weak.color.scale_alpha(0.35).into());
        s.text_color = p.background.base.text;
    }
    if !escolhida && matches!(status, button::Status::Hovered) {
        s.background = Some(p.primary.weak.color.into());
        s.text_color = p.primary.weak.text;
    }
    if hoje {
        s.border = iced::Border { color: p.primary.strong.color, width: 1.0, radius: 4.0.into() };
    } else {
        s.border.radius = 4.0.into();
    }
    s
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn grade_do_mes_comeca_no_dia_da_semana_certo() {
        // 1º de novembro de 2026 é um domingo; 30 dias = 5 semanas.
        let nov = semanas(NaiveDate::from_ymd_opt(2026, 11, 17).unwrap());
        assert_eq!(nov.len(), 5);
        assert_eq!(nov[0][0].map(|d| d.day()), Some(1));
        assert_eq!(nov[4][1].map(|d| d.day()), Some(30));
        assert_eq!(nov[4][2], None);
        // 1º de dezembro de 2026 é uma terça.
        let dez = semanas(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap());
        assert_eq!(dez[0][..2], [None, None]);
        assert_eq!(dez[0][2].map(|d| d.day()), Some(1));
        assert_eq!(dez.iter().flatten().flatten().count(), 31);
        assert_eq!(titulo(NaiveDate::from_ymd_opt(2026, 3, 9).unwrap()), "Março de 2026");
    }
}
