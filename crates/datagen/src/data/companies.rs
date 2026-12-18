//! Words for fictional company names.

/// (activity in the corporate name, short word for the trade name).
pub(crate) const ACTIVITIES: &[(&str, &str)] = &[
    ("Comércio de Alimentos", "Alimentos"),
    ("Tecnologia da Informação", "Tech"),
    ("Serviços de Limpeza", "Limpeza"),
    ("Construções e Reformas", "Construtora"),
    ("Transportes", "Transportes"),
    ("Consultoria Empresarial", "Consultoria"),
    ("Comércio de Roupas", "Modas"),
    ("Indústria de Móveis", "Móveis"),
    ("Serviços Médicos", "Saúde"),
    ("Comércio de Materiais Elétricos", "Elétrica"),
    ("Educação e Treinamento", "Educação"),
    ("Logística", "Log"),
];

/// Legal-form suffixes of the corporate name.
pub(crate) const LEGAL_FORMS: &[&str] = &["Ltda", "S.A.", "ME", "EPP"];

/// Invented brand words for trade names.
pub(crate) const BRANDS: &[&str] = &[
    "Aurora",
    "Horizonte",
    "Estrela",
    "Atlas",
    "Vértice",
    "Nova Era",
    "Prisma",
    "Raiz",
    "Ponto Certo",
    "Boa Safra",
    "Sol Nascente",
    "Vale Verde",
];
