use super::{Error, INVALID};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Contract {
    Clt,
    Autonomo,
    Pj,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Basis {
    Hora,
    Plantao,
    Mensal,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Provento,
    Desconto,
    Encargo,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Adjustment {
    pub kind: Kind,
    pub label: String,
    pub amount: i64,
}

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Taxes {
    pub inss: i64,
    pub irrf: i64,
    pub fgts: i64,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Terms {
    pub contract: Contract,
    pub basis: Basis,
    pub rate: i64,
    pub units: i64,
    pub registration: String,
    pub dependents: i64,
    pub changes: Vec<Adjustment>,
    // Explicit values from accounting, or a restricted monthly estimate.
    pub manual: Option<Taxes>,
    pub note: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Amounts {
    pub base: i64,
    pub gross: i64,
    pub deductions: i64,
    pub net: i64,
    pub employer: i64,
    pub taxes: Taxes,
    pub ir_base: Option<i64>,
}

pub const MAX: i64 = 1_000_000_000;

// BRL cents. Truncate the contribution at each progressive band independently.
fn employee_inss(gross: i64) -> i64 {
    let mut lower = 0;
    let mut sum = 0;
    for (upper, bps) in [(162100, 750), (290284, 900), (435427, 1200), (847555, 1400)] {
        sum += (gross.min(upper) - lower).max(0) * bps / 10000;
        lower = upper;
    }
    sum
}

fn estimate(contract: Contract, gross: i64, dependents: i64) -> (Taxes, i64) {
    let (inss, fgts) = if contract == Contract::Clt {
        (employee_inss(gross), gross * 8 / 100)
    } else {
        (gross.min(847555) * 11 / 100, 0)
    };
    let base = (gross - (inss + dependents * 18959).max(60720)).max(0);
    let (bps, offset) = match base {
        ..=242880 => (0, 0),
        242881..=282665 => (750, 18216),
        282666..=375105 => (1500, 39416),
        375106..=466468 => (2250, 67549),
        _ => (2750, 90873),
    };
    let tax = (base * bps + 5000) / 10000 - offset;
    let reduction = match gross {
        ..=500000 => 31289,
        500001..=735000 => (97862 - (gross * 133145 + 500000) / 1000000).max(0),
        _ => 0,
    };
    (
        Taxes {
            inss,
            fgts,
            irrf: (tax - reduction).max(0),
        },
        base,
    )
}

pub fn calculate(month: NaiveDate, worked: i64, terms: &Terms) -> Result<Amounts, Error> {
    if !(0..=MAX).contains(&terms.rate)
        || !(0..=1000).contains(&terms.units)
        || !(0..=50).contains(&terms.dependents)
        || terms.changes.len() > 50
        || terms.registration.chars().count() > 64
        || terms.note.chars().count() > 500
    {
        return Err((
            INVALID,
            "Confira o valor, as quantidades e o tamanho das observações.",
        ));
    }
    let base = match terms.basis {
        Basis::Hora => (terms.rate * worked + 1800) / 3600,
        Basis::Plantao => terms.rate * terms.units,
        Basis::Mensal => terms.rate,
    };
    let (mut gross, mut deductions, mut employer) = (base, 0, 0);
    for a in &terms.changes {
        if !(1..=MAX).contains(&a.amount)
            || a.label.trim().is_empty()
            || a.label.chars().count() > 80
        {
            return Err((
                INVALID,
                "Informe a descrição e um valor positivo em cada lançamento.",
            ));
        }
        match a.kind {
            Kind::Provento => gross += a.amount,
            Kind::Desconto => deductions += a.amount,
            Kind::Encargo => employer += a.amount,
        }
    }
    if gross > MAX || employer > MAX {
        return Err((INVALID, "Valor acima do limite da folha."));
    }
    let (taxes, ir_base) = if let Some(values) = &terms.manual {
        if [values.inss, values.irrf, values.fgts]
            .iter()
            .any(|n| !(0..=MAX).contains(n))
        {
            return Err((INVALID, "Valores de tributos inválidos."));
        }
        (values.clone(), None)
    } else {
        if month.year() != 2026 || terms.contract == Contract::Pj {
            return Err((
                INVALID,
                "Informe as retenções e os encargos conferidos pela contabilidade.",
            ));
        }
        let (values, base) = estimate(terms.contract, gross, terms.dependents);
        (values, Some(base))
    };
    deductions += taxes.inss + taxes.irrf;
    employer += taxes.fgts;
    if deductions > gross {
        return Err((INVALID, "Os descontos ultrapassam o valor bruto."));
    }
    Ok(Amounts {
        base,
        gross,
        deductions,
        net: gross - deductions,
        employer,
        taxes,
        ir_base,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bands_and_reduction() {
        assert_eq!(employee_inss(162100), 12157);
        assert_eq!(employee_inss(290284), 23693);
        assert_eq!(employee_inss(847555), 98807);
        assert_eq!(employee_inss(1000000), employee_inss(847555));
        let (taxes, _) = estimate(Contract::Clt, 500000, 0);
        assert_eq!((taxes.irrf, taxes.fgts), (0, 40000));
        let (taxes, base) = estimate(Contract::Autonomo, 600000, 0);
        assert_eq!((taxes.inss, taxes.fgts, base), (66000, 0, 534000));
        assert_eq!(taxes.irrf, 38002);
    }
}
