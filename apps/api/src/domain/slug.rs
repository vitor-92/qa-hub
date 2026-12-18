/// Turns a display name into a URL-safe slug: lowercase ASCII letters and
/// digits separated by single dashes. Returns `None` when nothing usable is
/// left (for example a name made only of punctuation).
#[must_use]
pub fn slugify(name: &str) -> Option<String> {
    let mut slug = String::with_capacity(name.len());
    let mut pending_dash = false;

    for ch in name.chars() {
        let folded = fold_to_ascii(ch);
        if folded.is_ascii_alphanumeric() {
            if pending_dash && !slug.is_empty() {
                slug.push('-');
            }
            slug.push(folded.to_ascii_lowercase());
            pending_dash = false;
        } else {
            pending_dash = true;
        }
    }

    slug.truncate(MAX_SLUG_LEN);
    let trimmed = slug.trim_end_matches('-');
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

const MAX_SLUG_LEN: usize = 48;

/// Maps the accented letters common in Portuguese and Spanish names to their
/// ASCII base letter so "Aplicação" becomes "aplicacao" instead of "aplica-o".
const fn fold_to_ascii(ch: char) -> char {
    match ch {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'Á' | 'À' | 'Â' | 'Ã' | 'Ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' | 'Ì' | 'Î' | 'Ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' | 'Ù' | 'Û' | 'Ü' => 'u',
        'ç' | 'Ç' => 'c',
        'ñ' | 'Ñ' => 'n',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::slugify;

    #[test]
    fn lowercases_and_joins_words_with_dashes() {
        assert_eq!(slugify("Payments Squad").as_deref(), Some("payments-squad"));
    }

    #[test]
    fn collapses_runs_of_separators_and_trims_edges() {
        assert_eq!(slugify("  QA --  Hub!! ").as_deref(), Some("qa-hub"));
    }

    #[test]
    fn folds_portuguese_accents() {
        assert_eq!(
            slugify("Aplicação de Crédito").as_deref(),
            Some("aplicacao-de-credito")
        );
    }

    #[test]
    fn rejects_names_without_any_letter_or_digit() {
        assert_eq!(slugify("***"), None);
        assert_eq!(slugify(""), None);
    }

    #[test]
    fn truncates_long_names_without_a_trailing_dash() {
        let slug = slugify(&"ab ".repeat(40)).unwrap_or_default();
        assert!(slug.len() <= 48);
        assert!(!slug.ends_with('-'));
    }
}
