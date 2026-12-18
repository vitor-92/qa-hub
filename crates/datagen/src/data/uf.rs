//! Brazilian federative units (states plus the Federal District) and the
//! per-state facts the generators need.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// A Brazilian state or the Federal District, serialized as its two-letter
/// code (`"SP"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
#[allow(missing_docs)]
pub enum Uf {
    Ac,
    Al,
    Ap,
    Am,
    Ba,
    Ce,
    Df,
    Es,
    Go,
    Ma,
    Mt,
    Ms,
    Mg,
    Pa,
    Pb,
    Pr,
    Pe,
    Pi,
    Rj,
    Rn,
    Rs,
    Ro,
    Rr,
    Sc,
    Sp,
    Se,
    To,
}

/// The string is not a two-letter state code.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("unknown state code {0:?}")]
pub struct ParseUfError(pub String);

pub(crate) struct UfInfo {
    pub(crate) code: &'static str,
    pub(crate) name: &'static str,
    /// Inclusive CEP ranges assigned by Correios, as 8-digit numbers.
    pub(crate) cep_ranges: &'static [(u32, u32)],
    /// Area codes (DDD) in use in the state.
    pub(crate) ddds: &'static [u8],
    /// A few real municipalities of the state.
    pub(crate) cities: &'static [&'static str],
    /// The two-digit state code used in the Título de Eleitor.
    pub(crate) titulo_code: u8,
    /// The Receita Federal fiscal region, written as the 9th CPF digit.
    pub(crate) cpf_region: u8,
}

#[allow(clippy::too_many_arguments)] // a table row, read positionally
const fn info(
    code: &'static str,
    name: &'static str,
    cep_ranges: &'static [(u32, u32)],
    ddds: &'static [u8],
    cities: &'static [&'static str],
    titulo_code: u8,
    cpf_region: u8,
) -> UfInfo {
    UfInfo {
        code,
        name,
        cep_ranges,
        ddds,
        cities,
        titulo_code,
        cpf_region,
    }
}

/// Indexed by `Uf as usize`; a test keeps the order in sync.
#[rustfmt::skip]
static UFS: [UfInfo; 27] = [
    info("AC", "Acre", &[(69_900_000, 69_999_999)], &[68], &["Rio Branco", "Cruzeiro do Sul", "Sena Madureira"], 24, 2),
    info("AL", "Alagoas", &[(57_000_000, 57_999_999)], &[82], &["Maceió", "Arapiraca", "Palmeira dos Índios"], 17, 4),
    info("AP", "Amapá", &[(68_900_000, 68_999_999)], &[96], &["Macapá", "Santana", "Laranjal do Jari"], 25, 2),
    info("AM", "Amazonas", &[(69_000_000, 69_299_999), (69_400_000, 69_899_999)], &[92, 97], &["Manaus", "Parintins", "Itacoatiara"], 22, 2),
    info("BA", "Bahia", &[(40_000_000, 48_999_999)], &[71, 73, 74, 75, 77], &["Salvador", "Feira de Santana", "Vitória da Conquista"], 5, 5),
    info("CE", "Ceará", &[(60_000_000, 63_999_999)], &[85, 88], &["Fortaleza", "Caucaia", "Juazeiro do Norte"], 7, 3),
    info("DF", "Distrito Federal", &[(70_000_000, 72_799_999), (73_000_000, 73_699_999)], &[61], &["Brasília"], 20, 1),
    info("ES", "Espírito Santo", &[(29_000_000, 29_999_999)], &[27, 28], &["Vitória", "Vila Velha", "Serra"], 14, 7),
    info("GO", "Goiás", &[(72_800_000, 72_999_999), (73_700_000, 76_799_999)], &[62, 64], &["Goiânia", "Anápolis", "Aparecida de Goiânia"], 10, 1),
    info("MA", "Maranhão", &[(65_000_000, 65_999_999)], &[98, 99], &["São Luís", "Imperatriz", "Caxias"], 11, 3),
    info("MT", "Mato Grosso", &[(78_000_000, 78_899_999)], &[65, 66], &["Cuiabá", "Várzea Grande", "Rondonópolis"], 18, 1),
    info("MS", "Mato Grosso do Sul", &[(79_000_000, 79_999_999)], &[67], &["Campo Grande", "Dourados", "Três Lagoas"], 19, 1),
    info("MG", "Minas Gerais", &[(30_000_000, 39_999_999)], &[31, 32, 33, 34, 35, 37, 38], &["Belo Horizonte", "Uberlândia", "Juiz de Fora"], 2, 6),
    info("PA", "Pará", &[(66_000_000, 68_899_999)], &[91, 93, 94], &["Belém", "Ananindeua", "Santarém"], 13, 2),
    info("PB", "Paraíba", &[(58_000_000, 58_999_999)], &[83], &["João Pessoa", "Campina Grande", "Patos"], 12, 4),
    info("PR", "Paraná", &[(80_000_000, 87_999_999)], &[41, 42, 43, 44, 45, 46], &["Curitiba", "Londrina", "Maringá"], 6, 9),
    info("PE", "Pernambuco", &[(50_000_000, 56_999_999)], &[81, 87], &["Recife", "Jaboatão dos Guararapes", "Caruaru"], 8, 4),
    info("PI", "Piauí", &[(64_000_000, 64_999_999)], &[86, 89], &["Teresina", "Parnaíba", "Picos"], 15, 3),
    info("RJ", "Rio de Janeiro", &[(20_000_000, 28_999_999)], &[21, 22, 24], &["Rio de Janeiro", "Niterói", "Petrópolis"], 3, 7),
    info("RN", "Rio Grande do Norte", &[(59_000_000, 59_999_999)], &[84], &["Natal", "Mossoró", "Parnamirim"], 16, 4),
    info("RS", "Rio Grande do Sul", &[(90_000_000, 99_999_999)], &[51, 53, 54, 55], &["Porto Alegre", "Caxias do Sul", "Pelotas"], 4, 0),
    info("RO", "Rondônia", &[(76_800_000, 76_999_999)], &[69], &["Porto Velho", "Ji-Paraná", "Ariquemes"], 23, 2),
    info("RR", "Roraima", &[(69_300_000, 69_399_999)], &[95], &["Boa Vista", "Rorainópolis", "Caracaraí"], 26, 2),
    info("SC", "Santa Catarina", &[(88_000_000, 89_999_999)], &[47, 48, 49], &["Florianópolis", "Joinville", "Blumenau"], 9, 9),
    info("SP", "São Paulo", &[(1_000_000, 19_999_999)], &[11, 12, 13, 14, 15, 16, 17, 18, 19], &["São Paulo", "Campinas", "Santos"], 1, 8),
    info("SE", "Sergipe", &[(49_000_000, 49_999_999)], &[79], &["Aracaju", "Nossa Senhora do Socorro", "Lagarto"], 21, 5),
    info("TO", "Tocantins", &[(77_000_000, 77_999_999)], &[63], &["Palmas", "Araguaína", "Gurupi"], 27, 1),
];

impl Uf {
    /// Every state, in alphabetical order of the full name.
    pub const ALL: [Uf; 27] = [
        Uf::Ac,
        Uf::Al,
        Uf::Ap,
        Uf::Am,
        Uf::Ba,
        Uf::Ce,
        Uf::Df,
        Uf::Es,
        Uf::Go,
        Uf::Ma,
        Uf::Mt,
        Uf::Ms,
        Uf::Mg,
        Uf::Pa,
        Uf::Pb,
        Uf::Pr,
        Uf::Pe,
        Uf::Pi,
        Uf::Rj,
        Uf::Rn,
        Uf::Rs,
        Uf::Ro,
        Uf::Rr,
        Uf::Sc,
        Uf::Sp,
        Uf::Se,
        Uf::To,
    ];

    pub(crate) fn info(self) -> &'static UfInfo {
        &UFS[self as usize]
    }

    /// Two-letter code, e.g. `"SP"`.
    pub fn code(self) -> &'static str {
        self.info().code
    }

    /// Full name, e.g. `"São Paulo"`.
    pub fn name(self) -> &'static str {
        self.info().name
    }

    /// The Receita Federal fiscal region (0 to 9) that the 9th CPF digit encodes.
    pub fn cpf_region(self) -> u8 {
        self.info().cpf_region
    }

    /// States in a CPF fiscal region.
    pub fn in_cpf_region(region: u8) -> Vec<Uf> {
        Self::ALL
            .into_iter()
            .filter(|uf| uf.cpf_region() == region)
            .collect()
    }

    /// The state's Título de Eleitor code (01 to 27).
    pub fn titulo_code(self) -> u8 {
        self.info().titulo_code
    }

    /// The state with a given Título de Eleitor code. Code 28 (voters
    /// abroad) has no state and returns `None`.
    pub fn from_titulo_code(code: u8) -> Option<Uf> {
        Self::ALL.into_iter().find(|uf| uf.titulo_code() == code)
    }

    /// The state whose Correios range contains `cep` (8 digits as a number).
    pub fn from_cep(cep: u32) -> Option<Uf> {
        Self::ALL.into_iter().find(|uf| {
            uf.info()
                .cep_ranges
                .iter()
                .any(|&(low, high)| (low..=high).contains(&cep))
        })
    }
}

impl fmt::Display for Uf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for Uf {
    type Err = ParseUfError;

    /// Parses a two-letter code, ignoring case.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let code = s.trim();
        Self::ALL
            .into_iter()
            .find(|uf| uf.code().eq_ignore_ascii_case(code))
            .ok_or_else(|| ParseUfError(s.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_order_matches_enum() {
        // The serde name comes from the variant, the code from the table.
        for (i, uf) in Uf::ALL.into_iter().enumerate() {
            assert_eq!(uf as usize, i);
            let json = serde_json::to_string(&uf).unwrap();
            assert_eq!(json, format!("\"{}\"", uf.code()));
        }
    }

    #[test]
    fn titulo_codes_are_unique_and_cover_1_to_27() {
        let mut codes: Vec<u8> = Uf::ALL.iter().map(|uf| uf.titulo_code()).collect();
        codes.sort_unstable();
        assert_eq!(codes, (1..=27).collect::<Vec<u8>>());
    }

    #[test]
    fn cep_ranges_do_not_overlap() {
        for cep in (1_000_000..100_000_000).step_by(50_000) {
            let owners = Uf::ALL
                .iter()
                .filter(|uf| {
                    uf.info()
                        .cep_ranges
                        .iter()
                        .any(|&(l, h)| (l..=h).contains(&cep))
                })
                .count();
            assert!(owners <= 1, "CEP {cep} has {owners} states");
        }
        assert_eq!(Uf::from_cep(1_310_100), Some(Uf::Sp));
        assert_eq!(Uf::from_cep(70_040_010), Some(Uf::Df));
        assert_eq!(Uf::from_cep(999), None);
    }

    #[test]
    fn parses_codes() {
        assert_eq!("sp".parse::<Uf>().unwrap(), Uf::Sp);
        assert!("XX".parse::<Uf>().is_err());
        assert_eq!(serde_json::to_string(&Uf::Rj).unwrap(), "\"RJ\"");
    }
}
