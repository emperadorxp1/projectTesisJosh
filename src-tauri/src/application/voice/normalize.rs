//! Normalización de palabras para el seguimiento por voz (SPEC §5.5, pasos 1–2).
//!
//! Guion y transcripción se normalizan igual: minúsculas, sin acentos ni puntuación, y números
//! escritos con palabras convertidos a cifras («dos mil veinticuatro» → `2024`, «twenty one» →
//! `21`). Cada token conserva el rango de palabras originales que cubre, para mostrar el texto tal
//! cual y mover el cursor a la palabra correcta.

/// Token normalizado. `start..end` son índices de palabra del texto original.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub norm: String,
    pub start: usize,
    pub end: usize,
}

fn fold_char(c: char) -> Option<char> {
    let c = match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'Á' | 'À' | 'Ä' | 'Â' | 'Ã' => 'a',
        'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'Ó' | 'Ò' | 'Ö' | 'Ô' | 'Õ' => 'o',
        'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => 'u',
        'ñ' | 'Ñ' => 'n',
        'ç' | 'Ç' => 'c',
        c if c.is_alphanumeric() => return c.to_lowercase().next(),
        _ => return None,
    };
    Some(c)
}

/// Minúsculas, sin acentos y sin puntuación (`¿Qué?` → `que`, `2.024` → `2024`).
pub fn normalize_word(word: &str) -> String {
    word.chars().filter_map(fold_char).collect()
}

/// Tipo de palabra numérica, para saber si dos palabras forman un mismo número.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Num {
    /// 0–9.
    Unit(u64),
    /// 10–29 en una palabra (`once`, `veintidos`, `fifteen`).
    Teen(u64),
    /// 30, 40… 90.
    Ten(u64),
    /// 100–900 en español (`cien`, `doscientos`).
    Hundreds(u64),
    /// `hundred` (multiplica).
    Hundred,
    Thousand,
    Million,
}

fn number_word(w: &str) -> Option<Num> {
    use Num::*;
    let n = match w {
        "cero" | "zero" => Unit(0),
        "un" | "uno" | "una" | "one" => Unit(1),
        "dos" | "two" => Unit(2),
        "tres" | "three" => Unit(3),
        "cuatro" | "four" => Unit(4),
        "cinco" | "five" => Unit(5),
        "seis" | "six" => Unit(6),
        "siete" | "seven" => Unit(7),
        "ocho" | "eight" => Unit(8),
        "nueve" | "nine" => Unit(9),
        "diez" | "ten" => Teen(10),
        "once" | "eleven" => Teen(11),
        "doce" | "twelve" => Teen(12),
        "trece" | "thirteen" => Teen(13),
        "catorce" | "fourteen" => Teen(14),
        "quince" | "fifteen" => Teen(15),
        "dieciseis" | "sixteen" => Teen(16),
        "diecisiete" | "seventeen" => Teen(17),
        "dieciocho" | "eighteen" => Teen(18),
        "diecinueve" | "nineteen" => Teen(19),
        "veinte" | "twenty" => Ten(20),
        "veintiun" | "veintiuno" | "veintiuna" => Teen(21),
        "veintidos" => Teen(22),
        "veintitres" => Teen(23),
        "veinticuatro" => Teen(24),
        "veinticinco" => Teen(25),
        "veintiseis" => Teen(26),
        "veintisiete" => Teen(27),
        "veintiocho" => Teen(28),
        "veintinueve" => Teen(29),
        "treinta" | "thirty" => Ten(30),
        "cuarenta" | "forty" => Ten(40),
        "cincuenta" | "fifty" => Ten(50),
        "sesenta" | "sixty" => Ten(60),
        "setenta" | "seventy" => Ten(70),
        "ochenta" | "eighty" => Ten(80),
        "noventa" | "ninety" => Ten(90),
        "cien" | "ciento" => Hundreds(100),
        "doscientos" | "doscientas" => Hundreds(200),
        "trescientos" | "trescientas" => Hundreds(300),
        "cuatrocientos" | "cuatrocientas" => Hundreds(400),
        "quinientos" | "quinientas" => Hundreds(500),
        "seiscientos" | "seiscientas" => Hundreds(600),
        "setecientos" | "setecientas" => Hundreds(700),
        "ochocientos" | "ochocientas" => Hundreds(800),
        "novecientos" | "novecientas" => Hundreds(900),
        "hundred" => Hundred,
        "mil" | "thousand" => Thousand,
        "millon" | "millones" | "million" | "millions" => Million,
        _ => return None,
    };
    Some(n)
}

/// Acumulador de un número escrito con varias palabras.
#[derive(Default)]
struct NumberBuilder {
    total: u64,
    current: u64,
    last: Option<Num>,
    words: usize,
}

impl NumberBuilder {
    /// ¿Puede `next` continuar el número actual? Evita sumar listas («uno dos tres»).
    fn accepts(&self, next: Num) -> bool {
        use Num::*;
        let Some(last) = self.last else {
            return !matches!(next, Hundred); // «hundred» suelto no empieza un número
        };
        match (last, next) {
            (Ten(_), Unit(u)) => u > 0,
            (Hundreds(_) | Hundred, Unit(_) | Teen(_) | Ten(_)) => true,
            (Unit(_) | Teen(_) | Ten(_) | Hundreds(_) | Hundred, Thousand | Million) => true,
            (Unit(_), Hundred) => true,
            (Thousand, Unit(_) | Teen(_) | Ten(_) | Hundreds(_)) => true,
            (Million, Unit(_) | Teen(_) | Ten(_) | Hundreds(_) | Thousand) => true,
            _ => false,
        }
    }

    fn push(&mut self, n: Num) {
        use Num::*;
        match n {
            Unit(v) | Teen(v) | Ten(v) | Hundreds(v) => self.current += v,
            Hundred => self.current = self.current.max(1) * 100,
            Thousand => {
                self.total += self.current.max(1) * 1_000;
                self.current = 0;
            }
            Million => {
                self.total = (self.total + self.current.max(1)) * 1_000_000;
                self.current = 0;
            }
        }
        self.last = Some(n);
        self.words += 1;
    }

    fn value(&self) -> u64 {
        self.total + self.current
    }
}

/// Tokeniza y normaliza palabras originales. Las palabras que quedan vacías (solo puntuación) se
/// omiten; las secuencias de palabras numéricas se unen en un único token con la cifra.
pub fn tokenize<S: AsRef<str>>(words: &[S]) -> Vec<Token> {
    let norms: Vec<String> = words.iter().map(|w| normalize_word(w.as_ref())).collect();
    let mut out = Vec::with_capacity(norms.len());
    let mut i = 0;
    while i < norms.len() {
        if norms[i].is_empty() {
            i += 1;
            continue;
        }
        if let Some(n) = number_word(&norms[i]) {
            let mut b = NumberBuilder::default();
            let mut j = i;
            loop {
                // `j` siempre es una palabra numérica: la primera es `n`; las demás se comprobaron.
                b.push(number_word(&norms[j]).unwrap_or(n));
                let mut k = j + 1;
                // Conectores dentro del número: «treinta y dos», «one hundred and five».
                if k < norms.len()
                    && matches!(norms[k].as_str(), "y" | "and")
                    && k + 1 < norms.len()
                {
                    let ok = number_word(&norms[k + 1]).is_some_and(|m| b.accepts(m));
                    if ok {
                        k += 1;
                    }
                }
                match norms.get(k).and_then(|w| number_word(w)) {
                    Some(m) if b.accepts(m) => j = k,
                    _ => break,
                }
            }
            out.push(Token {
                norm: b.value().to_string(),
                start: i,
                end: j + 1,
            });
            i = j + 1;
            continue;
        }
        out.push(Token {
            norm: norms[i].clone(),
            start: i,
            end: i + 1,
        });
        i += 1;
    }
    out
}

/// Tokeniza un texto libre (transcripción) y devuelve solo las formas normalizadas.
pub fn normalize_text(text: &str) -> Vec<String> {
    let words: Vec<&str> = text.split_whitespace().collect();
    tokenize(&words).into_iter().map(|t| t.norm).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norms(text: &str) -> Vec<String> {
        normalize_text(text)
    }

    #[test]
    fn folds_case_accents_and_punctuation() {
        assert_eq!(normalize_word("¿Qué?"), "que");
        assert_eq!(normalize_word("Ñandú,"), "nandu");
        assert_eq!(normalize_word("—"), "");
        assert_eq!(normalize_word("2.024"), "2024");
        assert_eq!(norms("Buenos DÍAS, señor."), ["buenos", "dias", "senor"]);
    }

    #[test]
    fn spanish_numbers() {
        assert_eq!(norms("dos mil veinticuatro"), ["2024"]);
        assert_eq!(norms("treinta y dos personas"), ["32", "personas"]);
        assert_eq!(norms("ciento cinco"), ["105"]);
        assert_eq!(norms("mil novecientos noventa y nueve"), ["1999"]);
        assert_eq!(norms("tres millones"), ["3000000"]);
        assert_eq!(norms("el año 2024"), ["el", "ano", "2024"]);
    }

    #[test]
    fn english_numbers() {
        assert_eq!(norms("twenty one"), ["21"]);
        assert_eq!(norms("one hundred and five"), ["105"]);
        assert_eq!(norms("two thousand twenty four"), ["2024"]);
    }

    #[test]
    fn lists_and_connectors_are_not_merged() {
        assert_eq!(norms("uno dos tres"), ["1", "2", "3"]);
        assert_eq!(norms("cinco y seis"), ["5", "y", "6"]);
        assert_eq!(norms("treinta y casa"), ["30", "y", "casa"]);
        assert_eq!(norms("y"), ["y"]);
    }

    #[test]
    fn tokens_keep_original_word_ranges() {
        let words = ["Hola", "—", "dos", "mil", "veinte", "fin."];
        let t = tokenize(&words);
        assert_eq!(
            t,
            vec![
                Token {
                    norm: "hola".into(),
                    start: 0,
                    end: 1
                },
                Token {
                    norm: "2020".into(),
                    start: 2,
                    end: 5
                },
                Token {
                    norm: "fin".into(),
                    start: 5,
                    end: 6
                },
            ]
        );
    }
}
