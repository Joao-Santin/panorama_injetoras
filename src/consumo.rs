//! "Venda por Período": quanto de cada item saiu nos pedidos de venda concluídos
//! de um período, contando as composições.
//!
//! O consumo de um item é a venda direta dele mais o que foi usado dele em tudo
//! que o contém, em todos os níveis. Ex.: o bico 4000032 vai 2 por bomba 2000016
//! e 1 por filtro 2000724; vendidas 10 bombas e 5 filtros, o bico consumiu
//! 10 × 2 + 5 × 1 = 25. Se a bomba também levasse um filtro, o filtro de dentro
//! dela entraria no consumo do filtro (e no do bico, pelo filtro).
//!
//! As quantidades da composição entram com a perda cadastrada, igual à aba Necessidades.

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, Local, NaiveDate};

use crate::{
    locais::Locais,
    modelo::{ItemComposicao, ItemVenda, VendaConcluida},
};

/// Período de busca, com as duas pontas inclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Periodo {
    pub de: NaiveDate,
    pub ate: NaiveDate,
}

/// Qual data do pedido decide se ele entra no período.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum BaseData {
    /// Data de entrega; o pedido sem data de entrega vai pela data da venda.
    #[default]
    Entrega,
    Venda,
}

impl BaseData {
    pub const TODAS: [BaseData; 2] = [Self::Entrega, Self::Venda];

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Entrega => "Data de entrega",
            Self::Venda => "Data da venda",
        }
    }

    /// A data do pedido que conta para o período (`None` = não entra em nenhum).
    pub fn data(self, v: &VendaConcluida) -> Option<NaiveDate> {
        match self {
            Self::Entrega => v.dt_entrega.or(v.dt_venda),
            Self::Venda => v.dt_venda,
        }
    }
}

/// Atalhos do painel de filtro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Atalho {
    EsteMes,
    MesPassado,
    Ultimos90Dias,
    EsteAno,
}

impl Atalho {
    pub const TODOS: [Atalho; 4] = [Self::EsteMes, Self::MesPassado, Self::Ultimos90Dias, Self::EsteAno];

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::EsteMes => "Este mês",
            Self::MesPassado => "Mês passado",
            Self::Ultimos90Dias => "Últimos 90 dias",
            Self::EsteAno => "Este ano",
        }
    }

    pub fn periodo(self, hoje: NaiveDate) -> Periodo {
        let inicio_do_mes = hoje.with_day(1).unwrap_or(hoje);
        match self {
            Self::EsteMes => Periodo { de: inicio_do_mes, ate: hoje },
            Self::MesPassado => {
                let ate = inicio_do_mes.pred_opt().unwrap_or(inicio_do_mes);
                Periodo { de: ate.with_day(1).unwrap_or(ate), ate }
            }
            Self::Ultimos90Dias => Periodo { de: hoje - chrono::Duration::days(89), ate: hoje },
            Self::EsteAno => Periodo { de: NaiveDate::from_ymd_opt(hoje.year(), 1, 1).unwrap_or(hoje), ate: hoje },
        }
    }
}

pub fn hoje() -> NaiveDate {
    Local::now().date_naive()
}

impl Default for Periodo {
    /// Os últimos 90 dias.
    fn default() -> Self {
        Atalho::Ultimos90Dias.periodo(hoje())
    }
}

impl Periodo {
    pub fn contem(self, d: NaiveDate) -> bool {
        self.de <= d && d <= self.ate
    }

    /// Muda uma das pontas; se ela passar da outra, a outra vem junto.
    pub fn com_inicio(self, de: NaiveDate) -> Self {
        Self { de, ate: self.ate.max(de) }
    }

    pub fn com_fim(self, ate: NaiveDate) -> Self {
        Self { de: self.de.min(ate), ate }
    }

    /// "01/09/2026 a 30/11/2026".
    pub fn texto(self) -> String {
        format!("{} a {}", data_br(self.de), data_br(self.ate))
    }
}

/// "2026-11-30" → "30/11/2026".
pub fn data_br(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Venda direta de cada produto nos pedidos concluídos do período.
pub fn vendas_diretas(vendas: &[VendaConcluida], periodo: Periodo, base: BaseData) -> HashMap<i64, f64> {
    let mut total = HashMap::new();
    for v in vendas.iter().filter(|v| base.data(v).is_some_and(|d| periodo.contem(d))) {
        for &(cod, quant) in &v.itens {
            *total.entry(cod).or_insert(0.0) += quant;
        }
    }
    total
}

/// Consumo no período, item a item e com os locais juntados.
#[derive(Debug, Clone, Default)]
pub struct ConsumoPeriodo {
    /// Por código, cada cópia (almoxarifado, transformação...) separada do item de produção.
    pub separado: HashMap<i64, f64>,
    /// Pelo código do item de produção, já somando as cópias (ver `consumo_por_periodo`).
    pub juntado: HashMap<i64, f64>,
    /// O `juntado` dividido pelo código de onde veio cada quantidade (o pai ou a cópia): as
    /// partes do item de produção e das cópias dele somam exatamente o `juntado`.
    pub partes: HashMap<i64, f64>,
}

impl ConsumoPeriodo {
    /// Consumo do item; com `juntar`, o do item de produção com as cópias.
    pub fn de(&self, codigo: i64, juntar: bool) -> f64 {
        let mapa = if juntar { &self.juntado } else { &self.separado };
        mapa.get(&codigo).copied().unwrap_or(0.0)
    }

    /// Quanto do consumo juntado veio deste código, seja ele o pai ou uma cópia.
    pub fn parte(&self, codigo: i64) -> f64 {
        self.partes.get(&codigo).copied().unwrap_or(0.0)
    }
}

/// Consumo de cada item no período: a venda direta mais o que foi usado dele nas
/// composições de tudo que foi vendido, em todos os níveis.
///
/// Uma cópia em outro local (almoxarifado...) sem composição própria é aberta com a
/// composição do item de produção: é o mesmo produto guardado em outro lugar.
///
/// Com os locais juntados, toda cópia (transformação, almoxarifado...) vira o item de
/// produção (o pai) antes da explosão: a venda das cópias soma na venda do pai e a
/// explosão parte do pai, com a composição dele. Ex.: a bomba 2000016 junta a venda
/// dela com a de 2000924, 2100831 e 2101013, e o bico sai de 2 por bomba desse total.
/// Uma cópia que aparece dentro de uma composição também vira o pai.
///
/// Separado, cada item mostra só o que ele mesmo vendeu: o pai (ex.: 2000016) não
/// conta a venda das cópias de transformação dele, mesmo quando a cópia leva o pai
/// na composição. A explosão passa pelo pai do mesmo jeito, então os materiais dele
/// (bico, êmbolo...) contam a venda das cópias.
pub fn consumo_por_periodo(
    vendas: &[VendaConcluida],
    composicoes: Option<&HashMap<i64, Vec<ItemComposicao>>>,
    locais: &Locais,
    periodo: Periodo,
    base: BaseData,
) -> ConsumoPeriodo {
    consumo_das_vendas(vendas_diretas(vendas, periodo, base), composicoes, &copia_de(locais))
}

/// O mesmo consumo, separado em fatias do período (dia, mês...): `fatia` diz em qual cada
/// data cai. As fatias sem venda não vêm.
pub fn consumo_por_fatia(
    vendas: &[VendaConcluida],
    composicoes: Option<&HashMap<i64, Vec<ItemComposicao>>>,
    locais: &Locais,
    periodo: Periodo,
    base: BaseData,
    fatia: impl Fn(NaiveDate) -> NaiveDate,
) -> BTreeMap<NaiveDate, ConsumoPeriodo> {
    let mut diretas: BTreeMap<NaiveDate, HashMap<i64, f64>> = BTreeMap::new();
    for v in vendas {
        let Some(d) = base.data(v).filter(|d| periodo.contem(*d)) else { continue };
        let total = diretas.entry(fatia(d)).or_default();
        for &(cod, quant) in &v.itens {
            *total.entry(cod).or_insert(0.0) += quant;
        }
    }
    let copia_de = copia_de(locais);
    diretas.into_iter().map(|(d, v)| (d, consumo_das_vendas(v, composicoes, &copia_de))).collect()
}

/// "Venda Composição": os pedidos de venda em orçamento (coluna Vendas) abertos nas
/// composições, do mesmo jeito que a Venda por Período. Ex.: 6.000 cj vendidos de
/// 2100087 dão 6.000 nele e em cada item da composição dele pela conta cadastrada
/// (1 por conjunto → 6.000; a MP soma os kg que a composição pede).
pub fn consumo_em_aberto(
    vendas: &HashMap<i64, Vec<ItemVenda>>,
    composicoes: Option<&HashMap<i64, Vec<ItemComposicao>>>,
    locais: &Locais,
) -> ConsumoPeriodo {
    let diretas = vendas
        .iter()
        .map(|(cod, itens)| (*cod, itens.iter().map(|i| i.quant).sum::<f64>()))
        .filter(|(_, q)| *q != 0.0)
        .collect();
    consumo_das_vendas(diretas, composicoes, &copia_de(locais))
}

/// A Venda Composição aberta por PV: quanto cada pedido em orçamento põe em cada código.
#[derive(Debug, Clone, Default)]
pub struct PorPv {
    /// Por código, cada cópia separada do item de produção (como `ConsumoPeriodo::separado`).
    separado: HashMap<i64, Vec<(i64, f64)>>,
    /// Com os locais juntados, pelo código de onde veio (como `ConsumoPeriodo::partes`).
    partes: HashMap<i64, Vec<(i64, f64)>>,
}

impl PorPv {
    /// (PV, quantidade) do código, em ordem de PV, sem os locais juntados.
    pub fn de(&self, codigo: i64) -> &[(i64, f64)] {
        self.separado.get(&codigo).map_or(&[], Vec::as_slice)
    }

    /// (PV, quantidade) da parte deste código com os locais juntados.
    pub fn parte(&self, codigo: i64) -> &[(i64, f64)] {
        self.partes.get(&codigo).map_or(&[], Vec::as_slice)
    }
}

/// A conta da `consumo_em_aberto` feita pedido a pedido. Ex.: 3100104 com 30.000 vem
/// de cada PV que vendeu algo que o leva (direto ou pela composição).
pub fn consumo_em_aberto_por_pv(
    vendas: &HashMap<i64, Vec<ItemVenda>>,
    composicoes: Option<&HashMap<i64, Vec<ItemComposicao>>>,
    locais: &Locais,
) -> PorPv {
    let mut por_pv: BTreeMap<i64, HashMap<i64, f64>> = BTreeMap::new();
    for (cod, itens) in vendas {
        for i in itens.iter().filter(|i| i.quant != 0.0) {
            *por_pv.entry(i.pv).or_default().entry(*cod).or_insert(0.0) += i.quant;
        }
    }
    let copia_de = copia_de(locais);
    let mut r = PorPv::default();
    let guardar = |destino: &mut HashMap<i64, Vec<(i64, f64)>>, pv: i64, mapa: HashMap<i64, f64>| {
        for (cod, q) in mapa.into_iter().filter(|(_, q)| q.abs() > 1e-9) {
            destino.entry(cod).or_default().push((pv, q));
        }
    };
    // Em ordem de PV: cada lista já sai ordenada.
    for (pv, diretas) in por_pv {
        let c = consumo_das_vendas(diretas, composicoes, &copia_de);
        guardar(&mut r.separado, pv, c.separado);
        guardar(&mut r.partes, pv, c.partes);
    }
    r
}

/// Cópia em outro local → item de produção.
fn copia_de(locais: &Locais) -> HashMap<i64, i64> {
    locais.outros.iter().flat_map(|(alvo, v)| v.iter().map(move |x| (x.codigo, *alvo))).collect()
}

/// Abre as vendas diretas de cada produto nas composições (ver `consumo_por_periodo`).
fn consumo_das_vendas(
    diretas: HashMap<i64, f64>,
    composicoes: Option<&HashMap<i64, Vec<ItemComposicao>>>,
    copia_de: &HashMap<i64, i64>,
) -> ConsumoPeriodo {
    let vazio = HashMap::new();
    let mut diretas: Vec<(i64, f64)> = diretas.into_iter().collect();
    diretas.sort_by_key(|(c, _)| *c); // ordem fixa: a soma sai sempre igual
    let explodir = |juntar: bool| {
        let mut e = Explosao { composicoes: composicoes.unwrap_or(&vazio), copia_de, juntar, total: HashMap::new(), partes: HashMap::new() };
        // Juntando, a venda das cópias soma na do pai antes de explodir.
        let mut vendas: Vec<(i64, f64)> = Vec::new();
        for &(cod, qtd) in &diretas {
            e.somar(cod, qtd);
            let cod = e.no(cod);
            match vendas.iter_mut().find(|(c, _)| *c == cod) {
                Some((_, q)) => *q += qtd,
                None => vendas.push((cod, qtd)),
            }
        }
        for (cod, qtd) in vendas {
            e.abrir(cod, qtd, &mut vec![cod]);
        }
        (e.total, e.partes)
    };
    let (separado, _) = explodir(false);
    let (juntado, partes) = explodir(true);
    ConsumoPeriodo { separado, juntado, partes }
}

struct Explosao<'a> {
    composicoes: &'a HashMap<i64, Vec<ItemComposicao>>,
    /// Cópia em outro local → item de produção.
    copia_de: &'a HashMap<i64, i64>,
    /// Cada cópia vira o item de produção dela (o pai).
    juntar: bool,
    total: HashMap<i64, f64>,
    /// O mesmo total, pelo código original (antes de a cópia virar o pai).
    partes: HashMap<i64, f64>,
}

impl Explosao<'_> {
    /// Onde o código conta: juntando, a cópia vira o pai; separado, ele mesmo.
    fn no(&self, cod: i64) -> i64 {
        if self.juntar { self.copia_de.get(&cod).copied().unwrap_or(cod) } else { cod }
    }

    fn itens(&self, cod: i64) -> &[ItemComposicao] {
        match self.composicoes.get(&cod) {
            Some(itens) => itens,
            None => self.copia_de.get(&cod).and_then(|alvo| self.composicoes.get(alvo)).map_or(&[], Vec::as_slice),
        }
    }

    /// Item de produção da cópia (o próprio código, se não for cópia).
    fn pai(&self, cod: i64) -> i64 {
        self.copia_de.get(&cod).copied().unwrap_or(cod)
    }

    /// Soma `qtd` do código original `cod` onde ele conta (ver `no`).
    fn somar(&mut self, cod: i64, qtd: f64) {
        *self.total.entry(self.no(cod)).or_insert(0.0) += qtd;
        *self.partes.entry(cod).or_insert(0.0) += qtd;
    }

    /// Abre a composição de `qtd` de `cod`, somando cada item dela. `caminho` evita laço em
    /// cadastro circular.
    fn abrir(&mut self, cod: i64, qtd: f64, caminho: &mut Vec<i64>) {
        let itens: Vec<(i64, f64)> = self.itens(cod).iter().map(|i| (i.cod_insumo, i.qtd_para(qtd))).collect();
        for (insumo, q) in itens {
            let filho = self.no(insumo);
            if caminho.contains(&filho) || q == 0.0 {
                continue;
            }
            // Separado: a cópia que leva o próprio pai (ou outra cópia dele) não soma nele.
            let mesma_familia = self.copia_de.contains_key(&cod) && self.pai(filho) == self.pai(cod);
            if !mesma_familia {
                self.somar(insumo, q);
            }
            caminho.push(filho);
            self.abrir(filho, q, caminho);
            caminho.pop();
        }
    }
}

#[cfg(test)]
mod testes {
    use serde_json::json;

    use super::*;
    use crate::modelo::composicoes_de_json;

    fn d(dia: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, dia).unwrap()
    }

    fn venda(pv: i64, dia: u32, itens: &[(i64, f64)]) -> VendaConcluida {
        VendaConcluida { pv, dt_venda: Some(d(dia)), dt_entrega: None, itens: itens.to_vec() }
    }

    #[test]
    fn periodo_pela_entrega_ou_pela_venda() {
        let entregue = |pv, venda, entrega: Option<u32>| VendaConcluida {
            pv,
            dt_venda: Some(d(venda)),
            dt_entrega: entrega.map(d),
            itens: vec![(BOMBA, 1.0)],
        };
        // Vendido dia 5 e entregue dia 20; vendido dia 18 sem data de entrega.
        let vendas = [entregue(1, 5, Some(20)), entregue(2, 18, None)];
        let ate_15 = Periodo { de: d(1), ate: d(15) };
        let de_16 = Periodo { de: d(16), ate: d(30) };
        assert_eq!(vendas_diretas(&vendas, ate_15, BaseData::Venda).get(&BOMBA), Some(&1.0));
        assert_eq!(vendas_diretas(&vendas, de_16, BaseData::Venda).get(&BOMBA), Some(&1.0));
        assert_eq!(vendas_diretas(&vendas, ate_15, BaseData::Entrega).get(&BOMBA), None);
        assert_eq!(vendas_diretas(&vendas, de_16, BaseData::Entrega).get(&BOMBA), Some(&2.0));
    }

    /// (pai, [(filho, qtd, perda %)])
    type Comp<'x> = (i64, &'x [(i64, f64, f64)]);

    fn composicoes(c: &[Comp]) -> HashMap<i64, Vec<ItemComposicao>> {
        let linhas: Vec<_> = c
            .iter()
            .map(|(pai, itens)| {
                let insumos: Vec<_> = itens
                    .iter()
                    .map(|(f, q, p)| json!({"codInsumo": f.to_string(), "quant": q.to_string(), "pPerda": p.to_string()}))
                    .collect();
                json!({"cod": pai.to_string(), "insumos": insumos})
            })
            .collect();
        composicoes_de_json(&linhas)
    }

    const BOMBA: i64 = 2000016;
    const FILTRO: i64 = 2000724;
    const BICO: i64 = 4000032;
    const CORPO: i64 = 4000001;
    const RESINA: i64 = 3000050;

    #[test]
    fn bico_conta_a_venda_da_bomba_e_do_filtro() {
        let comp = composicoes(&[
            (BOMBA, &[(BICO, 2.0, 0.0), (CORPO, 1.0, 0.0)]),
            (FILTRO, &[(BICO, 1.0, 0.0)]),
            (CORPO, &[(RESINA, 0.05, 0.0)]),
        ]);
        let vendas = [venda(1, 3, &[(BOMBA, 10.0)]), venda(2, 10, &[(FILTRO, 5.0), (BICO, 7.0)])];
        let c = consumo_por_periodo(&vendas, Some(&comp), &Locais::default(), Periodo { de: d(1), ate: d(30) }, BaseData::Entrega).separado;
        assert_eq!(c[&BOMBA], 10.0);
        assert_eq!(c[&FILTRO], 5.0);
        assert_eq!(c[&BICO], 10.0 * 2.0 + 5.0 + 7.0, "bomba × 2 + filtro × 1 + venda direta");
        assert_eq!(c[&CORPO], 10.0);
        assert!((c[&RESINA] - 0.5).abs() < 1e-12, "desce todos os níveis");
    }

    #[test]
    fn composto_dentro_de_composto_soma_nos_dois() {
        // A bomba leva 1 filtro, e o filtro leva 1 bico: o filtro de dentro da bomba conta.
        let comp = composicoes(&[(BOMBA, &[(BICO, 2.0, 0.0), (FILTRO, 1.0, 0.0)]), (FILTRO, &[(BICO, 1.0, 0.0)])]);
        let vendas = [venda(1, 3, &[(BOMBA, 10.0), (FILTRO, 5.0)])];
        let c = consumo_por_periodo(&vendas, Some(&comp), &Locais::default(), Periodo { de: d(1), ate: d(30) }, BaseData::Entrega).separado;
        assert_eq!(c[&FILTRO], 15.0);
        assert_eq!(c[&BICO], 10.0 * 2.0 + 15.0);
    }

    #[test]
    fn so_o_periodo_e_com_perda() {
        let comp = composicoes(&[(BOMBA, &[(BICO, 2.0, 10.0)])]);
        let vendas = [venda(1, 1, &[(BOMBA, 1.0)]), venda(2, 15, &[(BOMBA, 10.0)]), venda(3, 30, &[(BOMBA, 100.0)])];
        let c = consumo_por_periodo(&vendas, Some(&comp), &Locais::default(), Periodo { de: d(1), ate: d(15) }, BaseData::Entrega).separado;
        assert_eq!(c[&BOMBA], 11.0, "as duas pontas entram");
        assert!((c[&BICO] - 11.0 * 2.2).abs() < 1e-9);
        let sem_data = [VendaConcluida { pv: 9, dt_venda: None, dt_entrega: None, itens: vec![(BOMBA, 5.0)] }];
        assert!(consumo_por_periodo(&sem_data, Some(&comp), &Locais::default(), Periodo { de: d(1), ate: d(30) }, BaseData::Entrega).separado.is_empty());
    }

    #[test]
    fn cadastro_circular_nao_trava() {
        let comp = composicoes(&[(BOMBA, &[(FILTRO, 1.0, 0.0)]), (FILTRO, &[(BOMBA, 1.0, 0.0), (BICO, 1.0, 0.0)])]);
        let vendas = [venda(1, 3, &[(BOMBA, 2.0)])];
        let c = consumo_por_periodo(&vendas, Some(&comp), &Locais::default(), Periodo { de: d(1), ate: d(30) }, BaseData::Entrega).separado;
        assert_eq!((c[&BOMBA], c[&FILTRO], c[&BICO]), (2.0, 2.0, 2.0));
    }

    #[test]
    fn copia_sem_composicao_usa_a_do_item_de_producao() {
        const COPIA: i64 = 9000016;
        let comp = composicoes(&[(BOMBA, &[(BICO, 2.0, 0.0)])]);
        let mut locais = Locais::default();
        locais.outros.insert(BOMBA, vec![crate::locais::Local { nome: "Almoxarifado".into(), codigo: COPIA, codigo_proprio: String::new(), estoque: 0.0 }]);
        locais.copias.insert(COPIA);
        let vendas = [venda(1, 3, &[(COPIA, 4.0), (BOMBA, 1.0)])];
        let c = consumo_por_periodo(&vendas, Some(&comp), &locais, Periodo { de: d(1), ate: d(30) }, BaseData::Entrega);
        assert_eq!((c.separado[&COPIA], c.separado[&BOMBA], c.separado[&BICO]), (4.0, 1.0, 10.0));
        // Juntando, a cópia do almoxarifado (que não leva a bomba) soma na bomba.
        assert_eq!((c.de(BOMBA, true), c.de(BICO, true)), (5.0, 10.0));
    }

    #[test]
    fn juntando_a_venda_das_copias_soma_no_pai_e_explode_pela_composicao_dele() {
        // Cópias de transformação da bomba: uma leva a bomba, outra tem composição diferente.
        const KIT: i64 = 2101013;
        const FORA: i64 = 2000924;
        const MANGUEIRA: i64 = 3000999;
        let comp = composicoes(&[
            (BOMBA, &[(BICO, 2.0, 0.0)]),
            (KIT, &[(BOMBA, 1.0, 0.0), (MANGUEIRA, 1.0, 0.0)]),
            (FORA, &[(CORPO, 1.0, 0.0)]),
            (FILTRO, &[(BICO, 1.0, 0.0)]),
        ]);
        let mut locais = Locais::default();
        let local = |codigo| crate::locais::Local { nome: "Transformação".into(), codigo, codigo_proprio: String::new(), estoque: 0.0 };
        locais.outros.insert(BOMBA, vec![local(KIT), local(FORA)]);
        locais.copias.extend([KIT, FORA]);
        let vendas = [venda(1, 3, &[(BOMBA, 960.0), (KIT, 1170.0), (FORA, 180.0), (FILTRO, 5.0)])];
        let c = consumo_por_periodo(&vendas, Some(&comp), &locais, Periodo { de: d(1), ate: d(30) }, BaseData::Entrega);
        assert_eq!(c.de(BOMBA, true), 960.0 + 1170.0 + 180.0);
        assert_eq!((c.parte(BOMBA), c.parte(KIT), c.parte(FORA)), (960.0, 1170.0, 180.0), "o que cada local vendeu");
        assert_eq!(c.de(BICO, true), 2.0 * 2310.0 + 5.0, "2 por bomba do total juntado + filtro");
        assert_eq!(c.de(MANGUEIRA, true), 0.0, "a explosão parte da composição do pai");
        assert_eq!(c.de(CORPO, true), 0.0);
        // Separado, a bomba mostra só a venda dela; cada cópia explode pela própria composição,
        // e o bico conta a bomba de dentro do kit.
        assert_eq!((c.de(BOMBA, false), c.de(KIT, false), c.de(MANGUEIRA, false), c.de(CORPO, false)), (960.0, 1170.0, 1170.0, 180.0));
        assert_eq!(c.de(BICO, false), 2.0 * (960.0 + 1170.0) + 5.0);
    }

    #[test]
    fn venda_em_aberto_abre_nas_composicoes() {
        let comp = composicoes(&[(BOMBA, &[(BICO, 1.0, 0.0), (FILTRO, 0.008621, 0.0)])]);
        let pedido = |pv, quant| ItemVenda {
            pv,
            cliente: String::new(),
            vendedor: String::new(),
            dt_venda: String::new(),
            dt_entrega: String::new(),
            quant,
        };
        let vendas = HashMap::from([(BOMBA, vec![pedido(1, 4000.0), pedido(2, 2000.0)])]);
        let c = consumo_em_aberto(&vendas, Some(&comp), &Locais::default());
        assert_eq!(c.de(BOMBA, false), 6000.0);
        assert_eq!(c.de(BICO, false), 6000.0);
        assert!((c.de(FILTRO, false) - 51.726).abs() < 1e-9);

        let pvs = consumo_em_aberto_por_pv(&vendas, Some(&comp), &Locais::default());
        assert_eq!(pvs.de(BICO), [(1, 4000.0), (2, 2000.0)]);
        assert_eq!(pvs.de(BOMBA), [(1, 4000.0), (2, 2000.0)]);
        let soma: f64 = pvs.de(FILTRO).iter().map(|(_, q)| q).sum();
        assert!((soma - 51.726).abs() < 1e-9);
    }

    #[test]
    fn fatias_somam_o_mesmo_que_o_periodo() {
        let comp = composicoes(&[(BOMBA, &[(BICO, 2.0, 0.0)])]);
        let vendas = [venda(1, 3, &[(BOMBA, 10.0)]), venda(2, 3, &[(BICO, 1.0)]), venda(3, 9, &[(BOMBA, 5.0)]), venda(4, 25, &[(BOMBA, 99.0)])];
        let p = Periodo { de: d(1), ate: d(15) };
        let f = consumo_por_fatia(&vendas, Some(&comp), &Locais::default(), p, BaseData::Entrega, |d| d);
        assert_eq!(f.keys().copied().collect::<Vec<_>>(), [d(3), d(9)]);
        assert_eq!((f[&d(3)].de(BICO, false), f[&d(9)].de(BICO, false)), (21.0, 10.0));
        let total = consumo_por_periodo(&vendas, Some(&comp), &Locais::default(), p, BaseData::Entrega);
        assert_eq!(f.values().map(|c| c.de(BICO, true)).sum::<f64>(), total.de(BICO, true));
    }

    #[test]
    fn partes_contam_a_copia_usada_na_composicao_e_fecham_com_o_total() {
        // A bomba leva o bico do almoxarifado; o filtro leva o de produção.
        const BICO_ALMOX: i64 = 9000001;
        let comp = composicoes(&[(BOMBA, &[(BICO_ALMOX, 2.0, 0.0)]), (FILTRO, &[(BICO, 1.0, 0.0)])]);
        let mut locais = Locais::default();
        locais.outros.insert(BICO, vec![crate::locais::Local { nome: "Almoxarifado".into(), codigo: BICO_ALMOX, codigo_proprio: String::new(), estoque: 0.0 }]);
        locais.copias.insert(BICO_ALMOX);
        let vendas = [venda(1, 3, &[(BOMBA, 10.0), (FILTRO, 3.0), (BICO, 4.0)])];
        let c = consumo_por_periodo(&vendas, Some(&comp), &locais, Periodo { de: d(1), ate: d(30) }, BaseData::Entrega);
        assert_eq!((c.parte(BICO), c.parte(BICO_ALMOX)), (7.0, 20.0));
        assert_eq!(c.de(BICO, true), 27.0);
    }

    #[test]
    fn kit_de_transformacao_que_leva_a_bomba_nao_conta_duas_vezes() {
        // O kit é cópia (transformação) da bomba e leva 1 bomba; a bomba leva 1 êmbolo.
        const KIT: i64 = 2101031;
        const EMBOLO: i64 = 4000017;
        let comp = composicoes(&[(KIT, &[(BOMBA, 1.0, 0.0)]), (BOMBA, &[(EMBOLO, 1.0, 0.0)])]);
        let mut locais = Locais::default();
        locais.outros.insert(BOMBA, vec![crate::locais::Local { nome: "Transformação".into(), codigo: KIT, codigo_proprio: String::new(), estoque: 0.0 }]);
        locais.copias.insert(KIT);
        let vendas = [venda(1, 3, &[(KIT, 853.0), (BOMBA, 600.0)])];
        let c = consumo_por_periodo(&vendas, Some(&comp), &locais, Periodo { de: d(1), ate: d(30) }, BaseData::Entrega);
        assert_eq!((c.de(KIT, false), c.de(BOMBA, false), c.de(EMBOLO, false)), (853.0, 600.0, 1453.0));
        assert_eq!(c.de(BOMBA, true), 1453.0, "1 bomba por kit, não 2");
        assert_eq!(c.de(EMBOLO, true), 1453.0, "1 para 1 com a bomba");
    }

    #[test]
    fn atalhos_e_pontas_do_periodo() {
        let hoje = d(30);
        assert_eq!(Atalho::EsteMes.periodo(hoje), Periodo { de: d(1), ate: hoje });
        let passado = Atalho::MesPassado.periodo(hoje);
        assert_eq!((passado.de.to_string(), passado.ate.to_string()), ("2026-10-01".into(), "2026-10-31".into()));
        assert_eq!(Atalho::Ultimos90Dias.periodo(hoje).de.to_string(), "2026-09-02", "90 dias contando hoje");
        assert_eq!(Atalho::EsteAno.periodo(hoje).de.to_string(), "2026-01-01");
        let p = Periodo { de: d(10), ate: d(20) };
        assert_eq!(p.com_inicio(d(25)), Periodo { de: d(25), ate: d(25) });
        assert_eq!(p.com_fim(d(5)), Periodo { de: d(5), ate: d(5) });
        assert_eq!(p.texto(), "10/11/2026 a 20/11/2026");
    }
}
