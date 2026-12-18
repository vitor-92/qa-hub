//! Brazilian identity, tax and registry documents. Each module offers a
//! `generate` function and a `validate` function that accepts the masked
//! and the unmasked form.

pub mod cep;
pub mod certidao;
pub mod cnh;
pub mod cnpj;
pub mod cpf;
pub mod ie;
pub mod pis;
pub mod plate;
pub mod renavam;
pub mod rg;
pub mod titulo;

pub use certidao::CertificateType;
pub use plate::PlateFormat;
